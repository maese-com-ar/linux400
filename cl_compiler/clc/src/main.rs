pub mod ast;
pub mod codegen;
pub mod compiler;
pub mod conditions;
pub mod declarations;
pub mod expressions;
pub mod logical_values;
pub mod parser;

use clap::Parser;
use l400::{catalog_object, write_string_attr, write_toolchain_manifest};
use std::process::Command;
use std::{fs, io::Read, os::unix::fs::MetadataExt, path::Path};

fn resolve_l400_lib_path() -> String {
    if let Ok(path) = std::env::var("L400_LIB_PATH") {
        return path;
    }

    for candidate in [
        "/lib/l400",
        "/opt/l400/lib",
        "../libl400/target/release",
        "../libl400/target/debug",
        "target/release",
        "target/debug",
    ] {
        let candidate_path = Path::new(candidate);
        if candidate_path.join("libl400.a").exists() || candidate_path.join("libl400.so").exists() {
            return candidate.to_string();
        }
    }

    String::from("../libl400/target/debug")
}

/// Compilador de Control Language (CL) nativo de Linux/400
#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Args {
    /// Archivo de fuente .clp
    #[arg(short, long)]
    input: String,

    /// Nuevo destino final; los objetos existentes nunca se sobrescriben.
    #[arg(short, long)]
    output: String,
}

fn compile(args: Args) -> Result<(), String> {
    println!("=== Compilando {} ===", args.input);
    // Keep located language diagnostics before output policy, and retain this
    // validated snapshot for emission rather than reading the source twice.
    let ast = compiler::Compiler::prepare_source(&args.input)?;
    let output = Path::new(&args.output);
    match output.symlink_metadata() {
        Ok(_) => return Err(
            "Output already exists; choose a new path or use the authenticated replacement command"
                .into(),
        ),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
        Err(error) => return Err(error.to_string()),
    }
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let temporary = tempfile::Builder::new()
        .prefix(".clc-")
        .tempdir_in(parent)
        .map_err(|e| e.to_string())?;
    let object = temporary.path().join("module.o");
    let executable = temporary.path().join("program");
    compiler::Compiler::emit_prepared(
        &args.input,
        &ast,
        object.to_str().ok_or("Invalid private object path")?,
    )?;
    println!("✔ Código objeto generado en {}", object.display());
    println!(
        "Llamando al linker para resolver dependencias a {}",
        args.output
    );
    let lib_path = resolve_l400_lib_path();
    let status = Command::new("cc")
        .arg(&object)
        .arg("-o")
        .arg(&executable)
        .arg(format!("-L{lib_path}"))
        .arg(format!("-Wl,-rpath,{lib_path}"))
        .arg("-ll400")
        .args(["-lm", "-ldl", "-lpthread"])
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err("Falla de linking final; output was not published".into());
    }
    println!("Proceso Completo de C/C++ Linker!");
    let metadata = executable.symlink_metadata().map_err(|e| e.to_string())?;
    if !metadata.file_type().is_file() || metadata.nlink() != 1 || metadata.mode() & 0o6000 != 0 {
        return Err("Invalid compiler output; output was not published".into());
    }
    let mut file = fs::File::open(&executable).map_err(|e| e.to_string())?;
    let mut magic = [0; 4];
    file.read_exact(&mut magic).map_err(|e| e.to_string())?;
    if magic != *b"\x7fELF" {
        return Err("Compiler output is not ELF; output was not published".into());
    }
    let artifact_only = l400::compiler::artifact_only_requested();
    if !artifact_only {
        println!(">> (3) Integrando al Single-Level Storage (zfs xattr)...");
        if !args.output.starts_with("/l400/") {
            println!(
                "  [WARN] La ruta destino '{}' no está bajo /l400/. ZFS/LSM ignorará este binario.",
                args.output
            );
        }
        catalog_object(&executable, "*PGM", Some("CL"), Some("CL compiled program"))
            .map_err(|e| e.to_string())?;
        write_toolchain_manifest(
            &executable,
            "clc",
            env!("CARGO_PKG_VERSION"),
            Some(&args.input),
        )
        .map_err(|e| e.to_string())?;
        // Preserve the legacy constructor marker; it is not a trusted signature.
        write_string_attr(&executable, "user.l400.signature", "manifest:v1")
            .map_err(|e| e.to_string())?;
    }
    file.sync_all().map_err(|e| e.to_string())?;
    fs::hard_link(&executable, output).map_err(|e| e.to_string())?;
    if let Err(error) = fs::File::open(parent).and_then(|directory| directory.sync_all()) {
        return Err(format!(
            "Output published at {}; directory sync failed, preserve the target and inspect: {error}",
            output.display()
        ));
    }
    if artifact_only {
        println!("ELF artifact emitted; authenticated service owns catalog publication.");
    } else {
        println!("✔ Objeto nativo L400 creado en '{}'", args.output);
    }
    Ok(())
}

fn main() {
    if let Err(error) = compile(Args::parse()) {
        eprintln!("✘ Falla al compilar: {error}");
        std::process::exit(1);
    }
}
