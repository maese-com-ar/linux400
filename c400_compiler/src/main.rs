use clap::Parser;
use l400::compiler::{self, NativeArtifact};
use l400::{catalog_object, write_toolchain_manifest};
use std::process::Command;
use std::{
    collections::BTreeSet,
    fs,
    io::Read,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
};

fn resolve_l400_lib_path() -> String {
    if let Ok(path) = std::env::var("L400_LIB_PATH") {
        return path;
    }

    for candidate in [
        "/lib/l400",
        "/opt/l400/lib",
        "target/release",
        "target/debug",
    ] {
        let candidate_path = Path::new(candidate);
        if candidate_path.join("libl400.a").exists() || candidate_path.join("libl400.so").exists() {
            return candidate.to_string();
        }
    }

    String::from("target/debug")
}

/// Compilador Híbrido C/400 nativo de Linux/400
#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Args {
    /// Archivo fuente en C (.c)
    #[arg(short, long)]
    input: String,
    /// Produce a bounded local service package from explicit formal exports.
    #[arg(long, conflicts_with_all=["module","link","prtf_config"], requires="service_descriptor")]
    srvpgm: bool,
    /// JSON full local service Descriptor, not an IBM binder source.
    #[arg(long, requires = "srvpgm")]
    service_descriptor: Option<PathBuf>,

    /// PRTFPGM1 configuration; artifact-only report main, not a module.
    #[arg(long, conflicts_with_all = ["module", "link", "include"])]
    prtf_config: Option<PathBuf>,

    /// Nuevo destino; nunca sobrescribe un objeto existente.
    #[arg(short, long)]
    output: String,
    /// Additional C header search directories.
    #[arg(short = 'I', long)]
    include: Vec<std::path::PathBuf>,
    /// Emit a non-executable native relocatable *MODULE instead of a program.
    #[arg(long, conflicts_with = "link")]
    module: bool,
    /// Snapshot an explicit native relocatable for static program binding (max 8).
    #[arg(long)]
    link: Vec<PathBuf>,
}

fn snapshot_modules(
    paths: &[PathBuf],
    private: &Path,
) -> Result<(Vec<PathBuf>, String), Box<dyn std::error::Error>> {
    if paths.len() > compiler::MAX_NATIVE_MODULES {
        return Err("At most 8 explicit modules may be bound".into());
    }
    let mut names = BTreeSet::new();
    let mut total = 0usize;
    let mut snapshots = Vec::new();
    let mut manifest = if paths.is_empty() {
        String::new()
    } else {
        format!(
            "binding_version=1\nbinding_mode=static\nmodule_count={}\n",
            paths.len()
        )
    };
    for (index, path) in paths.iter().enumerate() {
        if !names.insert(path.canonicalize()?) {
            return Err("Duplicate module input".into());
        }
        let bytes = compiler::read_native_module(path)?;
        total += bytes.len();
        if total > compiler::MAX_MODULE_INPUT_BYTES {
            return Err("Module inputs exceed 64MiB".into());
        }
        let copy = private.join(format!("module-{index}.o"));
        fs::write(&copy, &bytes)?;
        fs::set_permissions(&copy, fs::Permissions::from_mode(0o600))?;
        manifest.push_str(&format!(
            "module_{index}_sha256={}\nmodule_{index}_size={}\n",
            l400::storage::file_checksum(&copy)?,
            bytes.len()
        ));
        snapshots.push(copy);
    }
    Ok((snapshots, manifest))
}

fn compile(args: Args) -> Result<(), Box<dyn std::error::Error>> {
    println!("=== Compilación C/400 ===");
    println!("Fuente : {}", args.input);
    println!("Destino: {}", args.output);

    let output_path = Path::new(&args.output);
    match output_path.symlink_metadata() {
        Ok(_) => return Err(
            "Output already exists; choose a new path or use the authenticated replacement command"
                .into(),
        ),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
        Err(error) => return Err(error.into()),
    }
    let input = Path::new(&args.input).canonicalize()?;
    let parent = output_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    // A compiler or linker failure can touch only this private temporary output.
    // Publish on the same filesystem by an atomic hard link with no replacement.
    let temporary = tempfile::Builder::new()
        .prefix(".c400c-")
        .tempdir_in(parent)?;
    let executable = temporary.path().join("program");
    if args.srvpgm {
        let bytes = compiler::service::compile_c(
            &input,
            args.service_descriptor.as_deref().unwrap(),
            &args.include,
            temporary.path(),
        )?;
        let package = compiler::service::Package::decode(&bytes)?;
        fs::write(&executable, &bytes)?;
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o600))?;
        if !compiler::artifact_only_requested() {
            catalog_object(
                &executable,
                "*FILE",
                Some(compiler::service::ATTRIBUTE),
                Some("Local C service construction package"),
            )?;
            l400::auth::set_object_authorities(
                &executable,
                &[("*PUBLIC".into(), l400::auth::L400Authority::Exclude)].into(),
            )?;
            write_toolchain_manifest(
                &executable,
                "c400c",
                env!("CARGO_PKG_VERSION"),
                input.to_str(),
            )?;
        }
        fs::File::open(&executable)?.sync_all()?;
        fs::hard_link(&executable, output_path)?;
        if let Err(error) = fs::File::open(parent).and_then(|directory| directory.sync_all()) {
            return Err(format!("Service package published at {}; directory sync failed, preserve the target and inspect: {error}",output_path.display()).into());
        }
        println!(
            "Local SRVPGM package; no executable load. CONTRACT_SHA256={}",
            compiler::service::contract_digest(package.descriptor())?
        );
        return Ok(());
    }
    let (modules, binding) = snapshot_modules(&args.link, temporary.path())?;
    if !args.output.starts_with("/l400/") {
        println!(
            "  [WARN] La ruta destino '{}' no está bajo /l400/. ZFS y LSM podrían ignorarla.",
            args.output
        );
    }

    // Paso 1: Shell-Out a Clang (o cc como fallback) para generar el binario
    println!(">> (1) Resolviendo AST e inyectando runtime L400 via compilador C...");

    if let Some(config) = &args.prtf_config {
        if !compiler::artifact_only_requested() {
            return Err(
                "PRTFPGM1 requires artifact-only mode; authenticated service owns publication"
                    .into(),
            );
        }
        let config = compiler::prtf::read_config(config)?;
        let artifact = compiler::prtf::compile(
            &config,
            &input,
            temporary.path(),
            &Path::new(&resolve_l400_lib_path()).join("libl400.a"),
            false,
        )?;
        fs::rename(artifact, &executable)?;
    } else {
        // Detectar compilador disponible: clang preferido, cc como fallback
        let c_compiler = if std::process::Command::new("clang")
            .arg("--version")
            .output()
            .is_ok_and(|output| output.status.success())
        {
            "clang"
        } else {
            "cc"
        };
        println!("   Usando compilador: {}", c_compiler);

        let mut command = Command::new(c_compiler);
        command.arg(&input).arg("-o").arg(&executable);
        if args.module {
            command.args(["-c", "-fPIC"]);
        } else {
            let lib_path = resolve_l400_lib_path();
            command
                .args(&modules)
                .arg(format!("-L{}", lib_path))
                .arg(format!("-Wl,-rpath,{}", lib_path))
                .arg("-ll400")
                .args(["-lm", "-ldl", "-lpthread"]);
        }
        for include in &args.include {
            let include = include.canonicalize()?;
            command.arg("-I").arg(include);
        }
        if !command.status()?.success() {
            return Err("C compilation failed; output was not published".into());
        }
    }
    let metadata = executable.symlink_metadata()?;
    if !metadata.file_type().is_file() || metadata.nlink() != 1 || metadata.mode() & 0o6000 != 0 {
        return Err("Invalid compiler output; output was not published".into());
    }
    let mut file = fs::File::open(&executable)?;
    let mut header = [0; 64];
    file.read_exact(&mut header)?;
    let kind = if args.module {
        NativeArtifact::Module
    } else {
        NativeArtifact::Program
    };
    if !compiler::native_elf(&header, kind) {
        return Err(
            "Compiler output has an unsupported native ELF kind; output was not published".into(),
        );
    }
    if args.module {
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
    }
    println!("   [OK] Artefacto nativo ELF generado exitosamente.");
    let artifact_only = l400::compiler::artifact_only_requested();
    if !artifact_only {
        println!(">> (2) Integración Single-Level Storage (zfs xattr)...");
        catalog_object(
            &executable,
            if args.module { "*MODULE" } else { "*PGM" },
            Some("C"),
            Some(if args.module {
                "C/400 relocatable module"
            } else {
                "C/400 compiled program"
            }),
        )?;
        write_toolchain_manifest(
            &executable,
            "c400c",
            env!("CARGO_PKG_VERSION"),
            input.to_str(),
        )?;
        if !binding.is_empty() {
            let key = l400::storage::L400_TOOLCHAIN_MANIFEST_ATTR;
            let mut manifest = xattr_manifest(&executable)?;
            manifest.push_str(&binding);
            l400::storage::write_string_attr(&executable, key, &manifest)?;
        }
    }
    file.sync_all()?;
    fs::hard_link(&executable, output_path)?;
    if let Err(error) = fs::File::open(parent).and_then(|directory| directory.sync_all()) {
        return Err(format!("Output published at {}; directory sync failed, preserve the target and inspect: {error}",output_path.display()).into());
    }
    if artifact_only {
        println!("   [OK] ELF artifact emitted; authenticated service owns catalog publication.");
    } else if args.module {
        println!("   [OK] Tipificación completada (*MODULE asignado).");
    } else {
        println!("   [OK] Tipificación ZFS completada (*PGM asignado).");
    }
    println!("=== Creación Completada ===");
    Ok(())
}

fn xattr_manifest(path: &Path) -> Result<String, Box<dyn std::error::Error>> {
    l400::storage::read_string_attr(path, l400::storage::L400_TOOLCHAIN_MANIFEST_ATTR)?
        .ok_or_else(|| "Missing constructor manifest".into())
}

fn main() {
    if let Err(error) = compile(Args::parse()) {
        eprintln!("   [ERROR] {error}");
        std::process::exit(1);
    }
}
#[cfg(test)]
mod service_args {
    use super::*;
    #[test]
    fn service_mode_requires_descriptor_and_cannot_mix_program_module_or_report_profiles() {
        let base = ["c400c", "--input", "input.c", "--output", "output"];
        for extra in [
            vec!["--srvpgm"],
            vec!["--service-descriptor", "contract.json"],
            vec![
                "--srvpgm",
                "--service-descriptor",
                "contract.json",
                "--module",
            ],
            vec![
                "--srvpgm",
                "--service-descriptor",
                "contract.json",
                "--link",
                "mod.o",
            ],
            vec![
                "--srvpgm",
                "--service-descriptor",
                "contract.json",
                "--prtf-config",
                "report.json",
            ],
        ] {
            assert!(Args::try_parse_from(base.into_iter().chain(extra)).is_err());
        }
        assert!(
            Args::try_parse_from(base.into_iter().chain([
                "--srvpgm",
                "--service-descriptor",
                "contract.json",
                "-I",
                "include"
            ]))
            .is_ok()
        );
    }
}
