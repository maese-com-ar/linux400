//! Artifact compiler for the bounded COBOL/RPG local static service profiles.
#[path = "srv400c/borrowed.rs"]
mod borrowed;
#[path = "srv400c/resources.rs"]
mod resources;
use clap::{Parser, ValueEnum};
use l400::compiler::{self, service};
use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};
#[derive(Clone, Copy, Debug, ValueEnum)]
enum Language {
    Cobol,
    Rpg,
}
#[derive(Debug, Parser)]
#[command(
    version,
    about = "Compile a local COBOL/RPG static service package, never install or load it",
    after_help = "Borrowed artifact tools: srv400c borrowed --help (check-config, compile, inspect; C/COBOL/RPG/Rust). No installation or runtime activation. C/RPG/COBOL ABI3 packages/images: srv400c resources --help (language from config)."
)]
struct Args {
    #[arg(long, value_enum)]
    language: Language,
    #[arg(long)]
    input: PathBuf,
    #[arg(long)]
    config: PathBuf,
    #[arg(long)]
    output: PathBuf,
    /// Existing GnuCOBOL compiler, required for the COBOL profile.
    #[arg(long)]
    cobc: Option<PathBuf>,
    #[arg(short = 'I', long)]
    include: Vec<PathBuf>,
    #[arg(long)]
    rustc: Option<PathBuf>,
    #[arg(long)]
    frontend_rlib: Option<PathBuf>,
    #[arg(long)]
    frontend_dependencies: Option<PathBuf>,
    #[arg(long)]
    frontend_sha256: Option<String>,
}
fn run(a: Args) -> Result<(), Box<dyn std::error::Error>> {
    match a.output.symlink_metadata() {
        Ok(_) => return Err("Output exists; no implicit replacement".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let parent = a
        .output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(std::path::Path::new("."));
    let private = tempfile::Builder::new()
        .prefix(".srv400c-")
        .tempdir_in(parent)?;
    let bytes = match a.language {
        Language::Cobol => {
            if a.rustc.is_some()
                || a.frontend_rlib.is_some()
                || a.frontend_dependencies.is_some()
                || a.frontend_sha256.is_some()
            {
                return Err("Rust options do not apply to COBOL".into());
            }
            service::compile_cobol(
                &a.input,
                &a.config,
                private.path(),
                a.cobc
                    .as_deref()
                    .ok_or("Explicit existing --cobc required")?,
                &a.include,
            )?
        }
        Language::Rpg => {
            if a.cobc.is_some() || !a.include.is_empty() {
                return Err("COBOL/include options do not apply to pure RPG".into());
            }
            let tools = service::RpgTools {
                rustc: a.rustc.as_deref().ok_or("Explicit --rustc required")?,
                frontend: a
                    .frontend_rlib
                    .as_deref()
                    .ok_or("Explicit --frontend-rlib required")?,
                dependencies: a
                    .frontend_dependencies
                    .as_deref()
                    .ok_or("Explicit --frontend-dependencies required")?,
                frontend_sha256: a
                    .frontend_sha256
                    .as_deref()
                    .ok_or("Explicit --frontend-sha256 required")?,
            };
            service::compile_rpg(&a.input, &a.config, private.path(), &tools)?
        }
    };
    let package = service::Package::decode(&bytes)?;
    let stage = private.path().join("package");
    fs::write(&stage, &bytes)?;
    fs::set_permissions(&stage, fs::Permissions::from_mode(0o600))?;
    if !compiler::artifact_only_requested() {
        l400::catalog_object(
            &stage,
            "*FILE",
            Some(service::ATTRIBUTE),
            Some("Local static service construction package"),
        )?;
        l400::auth::set_object_authorities(
            &stage,
            &[("*PUBLIC".into(), l400::auth::L400Authority::Exclude)].into(),
        )?;
        l400::write_toolchain_manifest(
            &stage,
            "srv400c",
            env!("CARGO_PKG_VERSION"),
            a.input.to_str(),
        )?;
    }
    fs::File::open(&stage)?.sync_all()?;
    fs::hard_link(&stage, &a.output)?;
    if let Err(e) = fs::File::open(parent).and_then(|f| f.sync_all()) {
        return Err(format!(
            "Package published at {}; directory sync failed, preserve and inspect: {e}",
            a.output.display()
        )
        .into());
    }
    println!(
        "Local {} service package; CONTRACT_SHA256={}; no runtime activation",
        package.language(),
        service::contract_digest(package.descriptor())?
    );
    Ok(())
}
fn main() -> std::process::ExitCode {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("resources")) {
        return resources::main(std::env::args_os().skip(1));
    }
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("borrowed")) {
        return borrowed::main(std::env::args_os().skip(1));
    }
    match run(Args::parse()) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("srv400c: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}
