use clap::Parser;
use l400::{catalog_object, write_toolchain_manifest};
use std::process::Command;
use std::{fs, io::Read, os::unix::fs::MetadataExt, path::Path};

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

    /// Nuevo destino; nunca sobrescribe un objeto existente.
    #[arg(short, long)]
    output: String,
    /// Additional C header search directories.
    #[arg(short = 'I', long)]
    include: Vec<std::path::PathBuf>,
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
    if !args.output.starts_with("/l400/") {
        println!(
            "  [WARN] La ruta destino '{}' no está bajo /l400/. ZFS y LSM podrían ignorarla.",
            args.output
        );
    }

    // Paso 1: Shell-Out a Clang (o cc como fallback) para generar el binario
    println!(">> (1) Resolviendo AST e inyectando runtime L400 via compilador C...");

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

    let lib_path = resolve_l400_lib_path();

    let mut command = Command::new(c_compiler);
    command
        .arg(&input)
        .arg("-o")
        .arg(&executable)
        .arg(format!("-L{}", lib_path))
        .arg(format!("-Wl,-rpath,{}", lib_path))
        .arg("-ll400")
        .args(["-lm", "-ldl", "-lpthread"]);
    for include in &args.include {
        let include = include.canonicalize()?;
        command.arg("-I").arg(include);
    }
    if !command.status()?.success() {
        return Err("C compilation failed; output was not published".into());
    }
    let metadata = executable.symlink_metadata()?;
    if !metadata.file_type().is_file() || metadata.nlink() != 1 || metadata.mode() & 0o6000 != 0 {
        return Err("Invalid compiler output; output was not published".into());
    }
    let mut file = fs::File::open(&executable)?;
    let mut magic = [0; 4];
    file.read_exact(&mut magic)?;
    if magic != *b"\x7fELF" {
        return Err("Compiler output is not ELF; output was not published".into());
    }
    println!("   [OK] Artefacto nativo ELF generado exitosamente.");
    let artifact_only = l400::compiler::artifact_only_requested();
    if !artifact_only {
        println!(">> (2) Integración Single-Level Storage (zfs xattr)...");
        catalog_object(
            &executable,
            "*PGM",
            Some("C"),
            Some("C/400 compiled program"),
        )?;
        write_toolchain_manifest(
            &executable,
            "c400c",
            env!("CARGO_PKG_VERSION"),
            input.to_str(),
        )?;
    }
    file.sync_all()?;
    fs::hard_link(&executable, output_path)?;
    if let Err(error) = fs::File::open(parent).and_then(|directory| directory.sync_all()) {
        return Err(format!("Output published at {}; directory sync failed, preserve the target and inspect: {error}",output_path.display()).into());
    }
    if artifact_only {
        println!("   [OK] ELF artifact emitted; authenticated service owns catalog publication.");
    } else {
        println!("   [OK] Tipificación ZFS completada (*PGM asignado).");
    }
    println!("=== Creación Completada ===");
    Ok(())
}

fn main() {
    if let Err(error) = compile(Args::parse()) {
        eprintln!("   [ERROR] {error}");
        std::process::exit(1);
    }
}
