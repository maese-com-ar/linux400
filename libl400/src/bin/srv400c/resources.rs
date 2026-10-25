//! Artifact-only C/RPG/COBOL resource profile3 commands. Never enter installed runtime.
use clap::{Parser, Subcommand};
use l400::compiler::service::{
    self,
    resources::tool::{self, Config},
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
    about = "Build/inspect C/RPG/COBOL ABI3 resource packages (language from config) as data; never load, execute, install or resolve resources"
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
    /// Compile reviewed own source to a new package; language from configuration.
    Compile {
        #[arg(long)]
        input: PathBuf,
        #[arg(long)]
        config: PathBuf,
        #[arg(long)]
        output: PathBuf,
        #[command(flatten)]
        tools: CompileTools,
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
        #[command(flatten)]
        native: NativeTools,
    },
    /// Emit C SRVRES3 catalog metadata only; no xattrs, admission or native load.
    CatalogImage {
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
#[derive(clap::Args, Debug)]
struct NativeTools {
    /// Existing Rustc and exact compatible panic=unwind frontend; RPG only.
    /// Select its compiler-artifact from cargo test --no-run, not cargo build.
    #[arg(long,requires_all=["frontend_rlib","frontend_dependencies","frontend_sha256"])]
    rustc: Option<PathBuf>,
    #[arg(long, requires = "rustc")]
    frontend_rlib: Option<PathBuf>,
    #[arg(long, requires = "rustc")]
    frontend_dependencies: Option<PathBuf>,
    #[arg(long, requires = "rustc")]
    frontend_sha256: Option<String>,
}
impl NativeTools {
    fn view(&self) -> Option<service::image::RpgImageTools<'_>> {
        self.rustc
            .as_deref()
            .map(|rustc| service::image::RpgImageTools {
                rustc,
                frontend: self.frontend_rlib.as_deref().unwrap(),
                dependencies: self.frontend_dependencies.as_deref().unwrap(),
                frontend_sha256: self.frontend_sha256.as_deref().unwrap(),
            })
    }
}
#[derive(clap::Args, Debug)]
struct CompileTools {
    /// Explicit existing GnuCOBOL compiler; COBOL compilation only.
    #[arg(long)]
    cobc: Option<PathBuf>,
    /// Own header/copybook directories; C/COBOL compilation only.
    #[arg(short = 'I', long)]
    include: Vec<PathBuf>,
    #[command(flatten)]
    native: NativeTools,
}
impl CompileTools {
    fn view(&self) -> tool::Tools<'_> {
        tool::Tools {
            includes: &self.include,
            cobc: self.cobc.as_deref(),
            native: self.native.view(),
        }
    }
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
        Command::CheckConfig { config } => json(&Config::read(&config)?.report()?),
        Command::Inspect { input, config } => {
            let expected = config.as_deref().map(Config::read).transpose()?;
            json(&tool::inspect_package(
                &service::read(&input, l400::compiler::MAX_NATIVE_MODULE)?,
                expected.as_ref(),
            )?)
        }
        Command::BuildImage {
            input,
            config,
            output,
            native,
        } => {
            let c = Config::read(&config)?;
            let t = tool::Tools {
                includes: &[],
                cobc: None,
                native: native.view(),
            };
            let bytes = service::read(&input, l400::compiler::MAX_NATIVE_MODULE)?;
            c.validate_package(&bytes)?;
            c.validate_tools(&t, true)?;
            publish_new(&output, |work| {
                let bytes = c.build_image(&bytes, work, &t)?;
                let report = c.inspect_image(&bytes)?;
                Ok((bytes, report))
            })
        }
        Command::CatalogImage {
            input,
            config,
            output,
        } => {
            let c = Config::read(&config)?;
            let bundle = service::read(&input, l400::compiler::MAX_NATIVE_MODULE)?;
            publish_new(&output, |_| {
                let bytes = c.catalog_image(&bundle)?;
                let manifest =
                    l400::service::activation::binder::imports::resources::mixed::Manifest::decode(
                        &bytes,
                    )?;
                use sha2::Digest;
                let digest: String = sha2::Sha256::digest(&bytes)
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect();
                let report = serde_json::json!({"kind":"resource-catalog-metadata","language":manifest.language,"native_abi":3,"attribute":"SRVRES3","artifact_sha256":digest,"provenance_verified":false,"image_loaded":false,"runtime_activated":false});
                Ok((bytes, report))
            })
        }
        Command::InspectImage { input, config } => {
            let c = Config::read(&config)?;
            json(&c.inspect_image(&service::read(&input, l400::compiler::MAX_NATIVE_MODULE)?)?)
        }
        Command::Compile {
            input,
            config,
            output,
            tools,
        } => {
            let c = Config::read(&config)?;
            let tools = tools.view();
            c.validate_tools(&tools, false)?;
            publish_new(&output, |work| {
                let bytes = c.compile(&input, work, &tools)?;
                let report = tool::inspect_package(&bytes, Some(&c))?;
                Ok((bytes, report))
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
