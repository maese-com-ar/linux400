//! Artifact-only C resource profile3 commands. Never enter installed runtime.
use clap::{Parser, Subcommand};
use l400::compiler::service::{
    self,
    resources::{self, Config, Package, native_image},
};
use std::{
    ffi::OsString,
    fs,
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};
#[derive(Parser, Debug)]
#[command(
    name = "srv400c resources",
    version,
    about = "Build/inspect C ABI3 resource packages as data; never load, execute, install or resolve resources"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}
#[derive(Subcommand, Debug)]
enum Command {
    /// Validate contracts without a compiler, runtime, catalog or connection.
    CheckConfig {
        #[arg(long)]
        config: PathBuf,
    },
    /// Compile and partially link reviewed own C to a new package file only.
    Compile {
        #[arg(long)]
        input: PathBuf,
        #[arg(long)]
        config: PathBuf,
        #[arg(long)]
        output: PathBuf,
        #[arg(short = 'I', long)]
        include: Vec<PathBuf>,
    },
    /// Decode canonical data, hashes and required ELF symbols; never execute.
    Inspect {
        #[arg(long)]
        input: PathBuf,
        /// Optional exact descriptor/imports/resources/state expectation.
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// Link an own package to a new image bundle as data; never load it.
    BuildImage {
        #[arg(long)]
        input: PathBuf,
        #[arg(long)]
        config: PathBuf,
        #[arg(long)]
        output: PathBuf,
    },
    /// Inspect image admission against an exact config, without resolving resources.
    InspectImage {
        #[arg(long)]
        input: PathBuf,
        #[arg(long)]
        config: PathBuf,
    },
}
fn json(value: &serde_json::Value) -> Result<(), Box<dyn std::error::Error>> {
    let mut out = std::io::stdout().lock();
    serde_json::to_writer_pretty(&mut out, value)?;
    writeln!(out)?;
    Ok(())
}
fn publish_new(
    output: &Path,
    construct: impl FnOnce(&Path) -> Result<(Vec<u8>, serde_json::Value), Box<dyn std::error::Error>>,
) -> Result<(), Box<dyn std::error::Error>> {
    match output.symlink_metadata() {
        Ok(_) => return Err("Output exists; no implicit replacement".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .canonicalize()?;
    let private = tempfile::Builder::new()
        .prefix(".srv400c-resources-")
        .tempdir_in(&parent)?;
    let work = private.path().join("build");
    fs::create_dir(&work)?;
    let (bytes, report) = construct(&work)?;
    let stage = private.path().join("artifact");
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&stage)?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    fs::hard_link(&stage, output)?;
    if let Err(e) = fs::File::open(&parent).and_then(|f| f.sync_all()) {
        return Err(format!(
            "Resource artifact published at {}; directory sync failed, preserve and inspect: {e}",
            output.display()
        )
        .into());
    }
    json(&report)
}
fn run(command: Command) -> Result<(), Box<dyn std::error::Error>> {
    match command {
        Command::CheckConfig { config } => {
            let c = Config::read(&config)?;
            json(
                &serde_json::json!({"config_version":1,"language":"c","native_abi":3,"valid":true,"config":c,"compiler_executed":false,"resources_resolved":false,"runtime_activated":false}),
            )
        }
        Command::Inspect { input, config } => {
            let p = Package::decode(&service::read(&input, l400::compiler::MAX_NATIVE_MODULE)?)?;
            if let Some(c) = config {
                p.validate_against(&Config::read(&c)?)?;
            }
            json(&p.report())
        }
        Command::BuildImage {
            input,
            config,
            output,
        } => {
            let c = Config::read(&config)?;
            let bytes = service::read(&input, l400::compiler::MAX_NATIVE_MODULE)?;
            let p = Package::decode(&bytes)?;
            p.validate_against(&c)?;
            publish_new(&output, |work| {
                let b = native_image::Bundle::new(&bytes, native_image::build(&bytes, work)?)?;
                b.validate_against(&c)?;
                Ok((b.bytes()?, b.report()))
            })
        }
        Command::InspectImage { input, config } => {
            let c = Config::read(&config)?;
            let b = native_image::Bundle::decode(&service::read(
                &input,
                l400::compiler::MAX_NATIVE_MODULE,
            )?)?;
            b.validate_against(&c)?;
            json(&b.report())
        }
        Command::Compile {
            input,
            config,
            output,
            include,
        } => {
            let c = Config::read(&config)?;
            publish_new(&output, |work| {
                let bytes = resources::compile_c(&c, &input, &include, work)?;
                let package = Package::decode(&bytes)?;
                package.validate_against(&c)?;
                Ok((bytes, package.report()))
            })
        }
    }
}
pub fn main(args: impl IntoIterator<Item = OsString>) -> std::process::ExitCode {
    match run(Cli::parse_from(args).command) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("srv400c resources: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}
#[cfg(test)]
#[path = "resources/tests.rs"]
mod tests;
