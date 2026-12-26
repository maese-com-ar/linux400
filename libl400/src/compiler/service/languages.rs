//! Language-specific static recipes. Compilation only; no runtime initialization.
use super::*;
use crate::service::activation::binder::{Mode, Scalar, cobol, rpg};
use l400_rpg_frontend::{
    ExecutionLimits, Program,
    native::{
        Kind,
        service::{Parameter, Passing, Signature},
    },
};
use std::{collections::BTreeSet, path::PathBuf};
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CobolExport {
    pub name: String,
    pub prefix: String,
    pub module: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CobolBindings {
    pub state_source: String,
    pub state_format: String,
    pub state_prefix: String,
    pub initial: l400_prtf::Values,
    pub exports: Vec<CobolExport>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CobolPlan {
    pub descriptor: Descriptor,
    pub bindings: CobolBindings,
}
impl CobolBindings {
    pub fn state(&self) -> io::Result<cobol::StateLayout> {
        if self.state_source.len() > 65536 {
            return Err(invalid("COBOL state DDS exceeds64KiB"));
        }
        let state = cobol::StateLayout::from_printer_record(
            &self.state_source,
            &self.state_format,
            &self.initial,
        )
        .map_err(invalid)?;
        state.copybooks(&self.state_prefix).map_err(invalid)?;
        Ok(state)
    }
    fn validate(&self, d: &Descriptor) -> io::Result<cobol::StateLayout> {
        d.validate().map_err(invalid)?;
        let state = self.state()?;
        let mut prefixes = BTreeSet::new();
        let mut modules = BTreeSet::new();
        if self.exports.len() != d.exports.len() {
            return Err(invalid("COBOL export/module table length"));
        }
        prefixes.insert(self.state_prefix.clone());
        for (spec, export) in self.exports.iter().zip(&d.exports) {
            if spec.name != export.name
                || !prefixes.insert(spec.prefix.clone())
                || !modules.insert(spec.module.clone())
            {
                return Err(invalid("COBOL ordered export/prefix/module mismatch"));
            }
            cobol::FrameLayout::new(export.clone())
                .and_then(|f| f.sources(&spec.prefix, &spec.module, &state))
                .map_err(invalid)?;
        }
        Ok(state)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RpgPlan {
    pub descriptor: Descriptor,
    pub steps: u64,
    pub call_depth: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RpgBindings {
    /// Exact native passing distinctions; outer VALUE also carries CONST.
    pub passing: Vec<Vec<String>>,
    pub steps: u64,
    pub call_depth: usize,
    pub frontend_sha256: String,
    pub emitted_sha256: String,
    pub native_prefix: String,
}
impl RpgBindings {
    pub fn limits(&self) -> ExecutionLimits {
        ExecutionLimits {
            steps: self.steps,
            call_depth: self.call_depth,
        }
    }
    pub fn signatures(&self, d: &Descriptor) -> io::Result<Vec<Signature>> {
        if self.passing.len() != d.exports.len() {
            return Err(invalid("RPG passing table length"));
        }
        let kind = |s: &Scalar| match *s {
            Scalar::Character { length } => Kind::Character(length as usize),
            Scalar::Decimal { precision, scale } => Kind::Packed(precision, scale),
            Scalar::Indicator => Kind::Indicator,
            Scalar::Int16 => Kind::Integer16,
        };
        let mut signatures = vec![];
        for (e, modes) in d.exports.iter().zip(&self.passing) {
            if modes.len() != e.parameters.len() {
                return Err(invalid("RPG formal mode table length"));
            }
            let mut parameters = vec![];
            for (p, mode) in e.parameters.iter().zip(modes) {
                let passing = match (mode.as_str(), p.mode) {
                    ("value", Mode::Value) => Passing::Value,
                    ("const", Mode::Value) => Passing::Const,
                    ("reference", Mode::CopyInOut) => Passing::Reference,
                    _ => return Err(invalid("Unsupported RPG formal passing mode")),
                };
                parameters.push(Parameter {
                    name: p.name.clone(),
                    kind: kind(&p.scalar),
                    passing,
                });
            }
            signatures.push(Signature {
                name: e.name.clone(),
                parameters,
                result: e.result.as_ref().map(kind),
            });
        }
        rpg::validate_exports(d, &signatures).map_err(invalid)?;
        l400_rpg_frontend::native::ControlBudget::new(self.limits()).map_err(invalid)?;
        for h in [&self.frontend_sha256, &self.emitted_sha256] {
            if !crate::compiler::rpg_descriptor::sha256_text(h) {
                return Err(invalid("RPG build digest"));
            }
        }
        Ok(signatures)
    }
}
fn native_prefix(d: &Descriptor, b: &RpgBindings, source_sha256: &str) -> io::Result<String> {
    let bytes = serde_json::to_vec(&(
        d,
        source_sha256,
        &b.passing,
        b.steps,
        b.call_depth,
        &b.frontend_sha256,
        &b.emitted_sha256,
    ))
    .map_err(invalid)?;
    Ok(format!("l400_rpg_{}", &crate::spool::digest(&bytes)[..40]))
}
pub(super) fn registration_offset(data: &[u8], exports: usize) -> io::Result<usize> {
    if data.starts_with(MAGIC) || data.starts_with(MAGIC2) {
        return Ok(0);
    }
    if data.starts_with(b"L400RPGSERVICE1\n") {
        let marks = data
            .iter()
            .enumerate()
            .take(MAX_RECIPE)
            .filter(|(_, b)| **b == b'\n')
            .take(3)
            .map(|(i, _)| i)
            .collect::<Vec<_>>();
        return if marks.len() == 3 {
            Ok(marks[2] + 1)
        } else {
            Err(invalid("RPG recipe prefix bounds"))
        };
    }
    if data.starts_with(b"L400COBREG1") {
        let mut at = b"L400COBREG1".len();
        let take = |at: &mut usize, max: usize| -> io::Result<()> {
            let end = at
                .checked_add(4)
                .filter(|n| *n <= data.len())
                .ok_or_else(|| invalid("COBOL recipe prefix truncated"))?;
            let n = u32::from_le_bytes(data[*at..end].try_into().unwrap()) as usize;
            if n == 0 || n > max {
                return Err(invalid("COBOL recipe prefix length"));
            }
            *at = end
                .checked_add(n)
                .filter(|n| *n <= data.len())
                .ok_or_else(|| invalid("COBOL recipe prefix truncated"))?;
            Ok(())
        };
        take(&mut at, 65536)?;
        for _ in 0..exports {
            take(&mut at, 63)?;
        }
        return Ok(at);
    }
    Err(invalid("Unknown static service language prefix"))
}
pub(super) fn bound_payload(d: &Descriptor, r: &Recipe, native: &[u8]) -> io::Result<Vec<u8>> {
    match r.language.as_deref() {
        Some("cobol")
            if r.rpg.is_none()
                && r.producer == format!("srv400c-{}-cobol1", env!("CARGO_PKG_VERSION")) =>
        {
            let b = r
                .cobol
                .as_ref()
                .ok_or_else(|| invalid("Missing COBOL construction metadata"))?;
            let state = b.validate(d)?;
            cobol::construction_payload(
                &state,
                &b.exports
                    .iter()
                    .map(|e| e.module.clone())
                    .collect::<Vec<_>>(),
                native,
            )
            .map_err(invalid)
        }
        Some("rpg")
            if r.cobol.is_none()
                && r.producer == format!("srv400c-{}-rpg1", env!("CARGO_PKG_VERSION")) =>
        {
            let b = r
                .rpg
                .as_ref()
                .ok_or_else(|| invalid("Missing RPG construction metadata"))?;
            if b.native_prefix != native_prefix(d, b, &r.source_sha256)? {
                return Err(invalid("RPG static factory identity mismatch"));
            }
            rpg::construction_payload(&b.signatures(d)?, b.limits(), native).map_err(invalid)
        }
        _ => Err(invalid("Unsupported or mixed language construction recipe")),
    }
}
fn encode(d: &Descriptor, r: Recipe, module: &[u8]) -> io::Result<Vec<u8>> {
    if !super::super::native_elf(module, super::super::NativeArtifact::Module) {
        return Err(invalid("Native relocatable required"));
    }
    let header = serde_json::to_vec(&r).map_err(invalid)?;
    if header.len() > MAX_RECIPE {
        return Err(invalid("Language construction metadata exceeds128KiB"));
    }
    let mut native = MAGIC2.to_vec();
    native.extend_from_slice(&(header.len() as u32).to_le_bytes());
    native.extend(header);
    native.extend_from_slice(module);
    let bytes = Artifact::encode(d, &bound_payload(d, &r, &native)?).map_err(invalid)?;
    Package::decode(&bytes)?;
    Ok(bytes)
}
fn command(mut command: Command, label: &str) -> io::Result<()> {
    if !command.status()?.success() {
        return Err(invalid(format!("{label} failed; no service package")));
    }
    Ok(())
}
fn write(path: PathBuf, bytes: impl AsRef<[u8]>) -> io::Result<()> {
    use std::io::Write;
    fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)?
        .write_all(bytes.as_ref())
}
pub fn compile_cobol(
    input: &Path,
    config: &Path,
    private: &Path,
    cobc: &Path,
    includes: &[PathBuf],
) -> io::Result<Vec<u8>> {
    let plan: CobolPlan = serde_json::from_slice(&read(config, MAX_RECIPE)?).map_err(invalid)?;
    let state = plan.bindings.validate(&plan.descriptor)?;
    let source = read(input, 65536)?;
    let capture = private.join("service-input.cob");
    write(capture.clone(), &source)?;
    let state_books = state
        .copybooks(&plan.bindings.state_prefix)
        .map_err(invalid)?;
    for (suffix, text) in [
        ("record.cpy", state_books.record),
        ("storage.cpy", state_books.storage),
        ("procedures.cpy", state_books.procedures),
    ] {
        write(private.join(format!("svcstate.{suffix}")), text)?;
    }
    for (name, bytes) in [
        (
            "l400_service_v1.h",
            include_bytes!("../../../include/l400_service_v1.h").as_slice(),
        ),
        (
            "l400_service_cobol_v1.h",
            include_bytes!("../../../include/l400_service_cobol_v1.h").as_slice(),
        ),
        (
            "l400_format_v1.h",
            include_bytes!("../../../../format_bindings/include/l400_format_v1.h").as_slice(),
        ),
    ] {
        write(private.join(name), bytes)?;
    }
    let mut objects = vec![];
    for (e, spec) in plan.descriptor.exports.iter().zip(&plan.bindings.exports) {
        let generated = cobol::FrameLayout::new(e.clone())
            .and_then(|f| f.sources(&spec.prefix, &spec.module, &state))
            .map_err(invalid)?;
        let stem = spec.prefix.to_ascii_lowercase().replace('-', "_");
        for (suffix, text) in [
            ("record.cpy", generated.record),
            ("storage.cpy", generated.storage),
            ("procedures.cpy", generated.procedures),
            ("args.h", generated.args_header),
            ("service.h", generated.service_header),
            ("shim.c", generated.shim),
        ] {
            write(private.join(format!("{stem}.{suffix}")), text)?;
        }
        let object = private.join(format!("{stem}.o"));
        let mut cc = Command::new("cc");
        cc.args([
            "-c", "-fPIC", "-std=c11", "-Wall", "-Wextra", "-Werror", "-I",
        ])
        .arg(private)
        .arg(private.join(format!("{stem}.shim.c")))
        .arg("-o")
        .arg(&object);
        command(cc, "COBOL native shim compilation")?;
        objects.push(object);
    }
    let native = private.join("cobol.o");
    let mut c = Command::new(cobc);
    c.args([
        "-free", "-Wall", "-Wextra", "-Werror", "-c", "-A", "-fPIC", "-I",
    ])
    .arg(private);
    for dir in includes {
        c.arg("-I").arg(dir.canonicalize()?);
    }
    c.arg(&capture).arg("-o").arg(&native);
    command(c, "GnuCOBOL module compilation")?;
    objects.push(native);
    let result = private.join("service-bound.o");
    let mut link = Command::new("ld");
    link.arg("-r").args(&objects).arg("-o").arg(&result);
    for e in &plan.descriptor.exports {
        link.arg(format!("--require-defined={}", e.native_symbol));
    }
    for e in &plan.bindings.exports {
        link.arg(format!("--require-defined={}", e.module));
    }
    command(link, "COBOL service partial link")?;
    let module = super::super::read_native_module(&result)?;
    encode(
        &plan.descriptor,
        Recipe {
            version: 2,
            producer: format!("srv400c-{}-cobol1", env!("CARGO_PKG_VERSION")),
            source_sha256: crate::spool::digest(&source),
            module_sha256: crate::spool::digest(&module),
            language: Some("cobol".into()),
            cobol: Some(plan.bindings),
            rpg: None,
        },
        &module,
    )
}
pub struct RpgTools<'a> {
    pub rustc: &'a Path,
    pub frontend: &'a Path,
    pub dependencies: &'a Path,
    pub frontend_sha256: &'a str,
}
pub fn compile_rpg(
    input: &Path,
    config: &Path,
    private: &Path,
    tools: &RpgTools<'_>,
) -> io::Result<Vec<u8>> {
    let plan: RpgPlan = serde_json::from_slice(&read(config, MAX_RECIPE)?).map_err(invalid)?;
    plan.descriptor.validate().map_err(invalid)?;
    let source = read(input, 65536)?;
    let text = std::str::from_utf8(&source).map_err(invalid)?;
    let p = Program::compile(text).map_err(invalid)?;
    let names = plan
        .descriptor
        .exports
        .iter()
        .map(|e| e.name.as_str())
        .collect::<Vec<_>>();
    let signatures = p.service_signatures(&names).map_err(invalid)?;
    rpg::validate_exports(&plan.descriptor, &signatures).map_err(invalid)?;
    let mut emitted = p.emit_service_module(&names).map_err(invalid)?;
    let frontend = tools.frontend.canonicalize()?;
    let deps = tools.dependencies.canonicalize()?;
    if !deps.is_dir()
        || frontend.extension().is_none_or(|x| x != "rlib")
        || fs::metadata(&frontend)?.len() > 512 * 1024 * 1024
        || crate::storage::file_checksum(&frontend).map_err(invalid)? != tools.frontend_sha256
    {
        return Err(invalid(
            "Explicit matching frontend rlib/SHA/dependency directory required",
        ));
    }
    let mut bindings = RpgBindings {
        passing: signatures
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
            .collect(),
        steps: plan.steps,
        call_depth: plan.call_depth,
        frontend_sha256: tools.frontend_sha256.into(),
        emitted_sha256: crate::spool::digest(emitted.as_bytes()),
        native_prefix: String::new(),
    };
    bindings.native_prefix =
        native_prefix(&plan.descriptor, &bindings, &crate::spool::digest(&source))?;
    bindings.signatures(&plan.descriptor)?;
    let prefix = &bindings.native_prefix;
    emitted.push_str(&format!("\n#[unsafe(no_mangle)] pub fn {prefix}_create()->Result<native::service::ErasedService,Diagnostic>{{native::service::ErasedService::create::<Service>()}}\n#[unsafe(no_mangle)] pub fn {prefix}_signatures()->Vec<native::service::Signature>{{<Service as NativeService>::signatures()}}\n"));
    let rust = private.join("service.rs");
    write(rust.clone(), emitted)?;
    let object = private.join("service.o");
    let mut c = Command::new(tools.rustc);
    c.args([
        "--edition=2024",
        "--crate-type=lib",
        "--emit=obj",
        "--crate-name",
        "l400_local_rpg_service",
        "-C",
        "opt-level=1",
        "-C",
        "debuginfo=0",
        "--extern",
    ])
    .arg(format!("l400_rpg_frontend={}", frontend.display()))
    .arg("-L")
    .arg(format!("dependency={}", deps.display()))
    .arg(rust)
    .arg("-o")
    .arg(&object);
    command(c, "RPG native service object compilation")?;
    let module = super::super::read_native_module(&object)?;
    encode(
        &plan.descriptor,
        Recipe {
            version: 2,
            producer: format!("srv400c-{}-rpg1", env!("CARGO_PKG_VERSION")),
            source_sha256: crate::spool::digest(&source),
            module_sha256: crate::spool::digest(&module),
            language: Some("rpg".into()),
            cobol: None,
            rpg: Some(bindings),
        },
        &module,
    )
}
