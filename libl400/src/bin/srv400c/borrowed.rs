//! Artifact-only developer commands. Deliberately no catalog/load/activate mode.
use clap::{Parser, Subcommand, ValueEnum};
use l400::compiler::service::{self, borrowed::tool};
use std::{
    ffi::OsString,
    fs,
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};
#[derive(Parser, Debug)]
#[command(
    name = "srv400c borrowed",
    version,
    about = "Construct or inspect local borrowed service artifacts; never install, load or approve execution"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}
#[derive(Subcommand, Debug)]
enum Command {
    /// Validate versioned configuration without running a compiler.
    CheckConfig {
        #[arg(long)]
        config: PathBuf,
    },
    /// Compile reviewed own source to a package or image bundle, never execute it.
    Compile {
        #[arg(long)]
        input: PathBuf,
        #[arg(long)]
        config: PathBuf,
        /// New path; existing files, directories and links are never replaced.
        #[arg(long)]
        output: PathBuf,
        #[arg(long, value_enum, default_value = "package")]
        emit: Emit,
        #[command(flatten)]
        tools: Tools,
    },
    /// Verify canonical data, hashes, typed contracts and ELF structure only.
    Inspect {
        #[arg(long)]
        input: PathBuf,
    },
}
#[derive(Clone, Copy, Debug, ValueEnum)]
enum Emit {
    Package,
    Image,
}
#[derive(clap::Args, Debug)]
struct Tools {
    /// Explicit existing GnuCOBOL compiler; COBOL only.
    #[arg(long)]
    cobc: Option<PathBuf>,
    /// Header/copybook directories; C/COBOL only.
    #[arg(short = 'I', long)]
    include: Vec<PathBuf>,
    /// Existing compiler and exact compatible unwind frontend; RPG/Rust only.
    #[arg(long,requires_all=["frontend_rlib","frontend_dependencies","frontend_sha256"])]
    rustc: Option<PathBuf>,
    #[arg(long, requires = "rustc")]
    frontend_rlib: Option<PathBuf>,
    #[arg(long, requires = "rustc")]
    frontend_dependencies: Option<PathBuf>,
    #[arg(long, requires = "rustc")]
    frontend_sha256: Option<String>,
}
impl Tools {
    fn view(&self) -> tool::Tools<'_> {
        tool::Tools {
            includes: &self.include,
            cobc: self.cobc.as_deref(),
            native: self
                .rustc
                .as_deref()
                .map(|rustc| service::image::RpgImageTools {
                    rustc,
                    frontend: self.frontend_rlib.as_deref().unwrap(),
                    dependencies: self.frontend_dependencies.as_deref().unwrap(),
                    frontend_sha256: self.frontend_sha256.as_deref().unwrap(),
                }),
        }
    }
}
fn json(value: &serde_json::Value) -> Result<(), Box<dyn std::error::Error>> {
    let mut out = std::io::stdout().lock();
    serde_json::to_writer_pretty(&mut out, value)?;
    writeln!(out)?;
    Ok(())
}
fn run(command: Command) -> Result<(), Box<dyn std::error::Error>> {
    match command {
        Command::CheckConfig { config } => {
            let c = tool::Config::read(&config)?;
            json(
                &serde_json::json!({"config_version":c.config_version,"language":c.language(),"valid":true,"source_not_compiled":true,"runtime_activated":false}),
            )
        }
        Command::Inspect { input } => json(&tool::inspect(&service::read(
            &input,
            l400::compiler::MAX_NATIVE_MODULE,
        )?)?),
        Command::Compile {
            input,
            config,
            output,
            emit,
            tools,
        } => {
            match output.symlink_metadata() {
                Ok(_) => return Err("Output exists; no implicit replacement".into()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
            let c = tool::Config::read(&config)?;
            let parent = output
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."))
                .canonicalize()?;
            let private = tempfile::Builder::new()
                .prefix(".srv400c-borrowed-")
                .tempdir_in(&parent)?;
            let workspace = private.path().join("build");
            fs::create_dir(&workspace)?;
            let bytes = c.construct(
                &input,
                &workspace,
                &tools.view(),
                match emit {
                    Emit::Package => tool::Emit::Package,
                    Emit::Image => tool::Emit::Image,
                },
            )?;
            let report = tool::inspect(&bytes)?;
            let stage = private.path().join("artifact");
            let mut f = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&stage)?;
            f.write_all(&bytes)?;
            f.sync_all()?;
            fs::hard_link(&stage, &output)?;
            if let Err(e) = fs::File::open(&parent).and_then(|f| f.sync_all()) {
                return Err(format!(
                    "Artifact published at {}; directory sync failed, preserve and inspect: {e}",
                    output.display()
                )
                .into());
            }
            json(&report)
        }
    }
}
pub fn main(args: impl IntoIterator<Item = OsString>) -> std::process::ExitCode {
    match run(Cli::parse_from(args).command) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("srv400c borrowed: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}
#[cfg(test)]
#[path = "borrowed/tests.rs"]
mod tests;
