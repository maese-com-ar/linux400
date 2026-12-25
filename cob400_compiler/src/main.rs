//! GnuCOBOL frontend integration. Standalone uses the caller; service owns its peer worker.
use clap::{Parser, ValueEnum};
use l400::compiler::{self, NativeArtifact};
use std::io::Read;
use std::{
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, ValueEnum)]
enum Format {
    Free,
    Fixed,
}

#[derive(Debug, Parser)]
#[command(version, about = "Compile COBOL with the Linux/400 runtime")]
struct Args {
    #[arg(short, long)]
    input: PathBuf,
    /// Local static service package; generated state/frame shims, no execution.
    #[arg(long,requires="service_config",conflicts_with_all=["module","sql_prefix","prtf_config","record_config","link"])]
    srvpgm: bool,
    #[arg(long, requires = "srvpgm")]
    service_config: Option<PathBuf>,
    /// New output path; existing objects are never overwritten.
    #[arg(short, long)]
    output: PathBuf,
    #[arg(long, value_enum, default_value = "free")]
    source_format: Format,
    /// Emit a non-executable native COBOL relocatable instead of a program.
    #[arg(long, conflicts_with = "link")]
    module: bool,
    /// Precompile COBSQL2 free source; programs borrow the authenticated job SQL context.
    #[arg(long)]
    sql_prefix: Option<String>,
    /// PRTFPGM1 artifact-only report configuration; free COBOL function entry.
    #[arg(long, conflicts_with_all = ["sql_prefix", "record_config", "module", "include", "link"])]
    prtf_config: Option<PathBuf>,
    /// COBREC1 SELECT/FD native module; explicit caller-owned PF/LF context.
    #[arg(long, requires="module", conflicts_with_all=["sql_prefix","prtf_config","srvpgm","include","link"])]
    record_config: Option<PathBuf>,
    /// Additional COBOL sources or native object files to link.
    #[arg(long)]
    link: Vec<PathBuf>,
    /// Copybook search directories.
    #[arg(short = 'I', long)]
    include: Vec<PathBuf>,
}

fn runtime_library() -> Result<PathBuf, String> {
    let directories = match std::env::var_os("L400_LIB_PATH") {
        Some(path) => vec![PathBuf::from(path)],
        None => [
            "/lib/l400",
            "/opt/l400/lib",
            "target/release",
            "target/debug",
        ]
        .into_iter()
        .map(PathBuf::from)
        .collect(),
    };
    directories
        .into_iter()
        .map(|p| p.join("libl400.a"))
        .find(|p| p.is_file())
        .ok_or_else(|| "libl400.a not found; set L400_LIB_PATH".to_string())?
        .canonicalize()
        .map_err(|e| e.to_string())
}

fn compile(args: Args) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(prefix) = &args.sql_prefix {
        l400::compiler::cobol_sql::validate_prefix(prefix).map_err(std::io::Error::other)?;
        if !matches!(args.source_format, Format::Free)
            || !args.include.is_empty()
            || !args.link.is_empty()
        {
            return Err("COBSQL2 requires free source, no includes or links; native context is supplied by its caller/job".into());
        }
        if !l400::compiler::artifact_only_requested() {
            return Err("COBSQL2 metadata belongs to the authenticated source worker; standalone SQL compilation requires artifact-only mode".into());
        }
    }
    // Compile and catalog in a private directory on the destination filesystem.
    // Publication by hard link is atomic and cannot replace an existing object.
    match args.output.symlink_metadata() {
        Ok(_) => return Err("Output already exists".into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
        Err(error) => return Err(error.into()),
    }
    let input = args.input.canonicalize()?;
    let parent = args
        .output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let temporary = tempfile::Builder::new()
        .prefix(".cob400c-")
        .tempdir_in(parent)?;
    let executable = temporary.path().join("program");
    if args.srvpgm {
        if !matches!(args.source_format, Format::Free) {
            return Err("Service COBOL profile requires free source".into());
        }
        let cobc = std::env::var_os("L400_COBOL_COMPILER")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("cobc"));
        let bytes = compiler::service::compile_cobol(
            &args.input,
            args.service_config.as_deref().unwrap(),
            temporary.path(),
            &cobc,
            &args.include,
        )?;
        std::fs::write(&executable, &bytes)?;
        std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o600))?;
        if !compiler::artifact_only_requested() {
            l400::catalog_object(
                &executable,
                "*FILE",
                Some(compiler::service::ATTRIBUTE),
                Some("Local COBOL static service package"),
            )?;
            l400::auth::set_object_authorities(
                &executable,
                &[("*PUBLIC".into(), l400::auth::L400Authority::Exclude)].into(),
            )?;
            l400::write_toolchain_manifest(
                &executable,
                "cob400c",
                env!("CARGO_PKG_VERSION"),
                input.to_str(),
            )?;
        }
        std::fs::File::open(&executable)?.sync_all()?;
        std::fs::hard_link(&executable, &args.output)?;
        if let Err(e) = std::fs::File::open(parent).and_then(|f| f.sync_all()) {
            return Err(format!(
                "Service package published at {}; sync failed, preserve and inspect: {e}",
                args.output.display()
            )
            .into());
        }
        return Ok(());
    }
    if let Some(config) = &args.record_config {
        if !matches!(args.source_format, Format::Free) || !compiler::artifact_only_requested() {
            return Err("COBREC1 requires free source, --module and artifact-only mode; caller owns context and libcob".into());
        }
        let mut bytes = Vec::new();
        std::io::Read::take(std::fs::File::open(config)?, 131073).read_to_end(&mut bytes)?;
        if bytes.len() > 131072 {
            return Err("COBREC1 configuration exceeds 128KiB".into());
        }
        let config = l400_rpg_frontend::cobol_records::Config::decode(&bytes)?;
        let output = l400_rpg_frontend::cobol_records::native::compile(
            l400_rpg_frontend::native_cobol::Options {
                prefix: "COBREC1".into(),
                source: input.clone(),
                output: temporary.path().join("records"),
                cobc: std::env::var_os("L400_COBOL_COMPILER").unwrap_or_else(|| "cobc".into()),
                cc: std::env::var_os("CC").unwrap_or_else(|| "cc".into()),
                ar: std::env::var_os("AR").unwrap_or_else(|| "ar".into()),
                nm: std::env::var_os("NM").unwrap_or_else(|| "nm".into()),
            },
            config,
        )?;
        std::fs::rename(output, &executable)?;
    } else if let Some(config) = &args.prtf_config {
        if !matches!(args.source_format, Format::Free) || !compiler::artifact_only_requested() {
            return Err("PRTFPGM1 requires free COBOL and artifact-only mode".into());
        }
        let config = compiler::prtf::read_config(config)?;
        let artifact = compiler::prtf::compile(
            &config,
            &input,
            temporary.path(),
            &runtime_library().map_err(std::io::Error::other)?,
            true,
        )?;
        std::fs::rename(artifact, &executable)?;
    } else if let Some(prefix) = args.sql_prefix {
        let tool = |name: &str, fallback: &str| -> Result<std::ffi::OsString, std::io::Error> {
            let value = std::env::var_os(name).unwrap_or_else(|| fallback.into());
            let path = Path::new(&value);
            Ok(if path.is_relative() && path.components().count() > 1 {
                std::env::current_dir()?.join(path).into_os_string()
            } else {
                value
            })
        };
        let output = l400_rpg_frontend::native_cobol::compile_module(
            l400_rpg_frontend::native_cobol::Options {
                prefix: prefix.clone(),
                source: input.clone(),
                output: temporary.path().join("sql"),
                cobc: tool("COBC", "cobc")?,
                cc: tool("CC", "cc")?,
                ar: tool("AR", "ar")?,
                nm: tool("NM", "nm")?,
            },
        )?;
        if args.module {
            std::fs::rename(output, &executable)?;
        } else {
            let source = std::fs::read_to_string(
                output
                    .parent()
                    .ok_or("Missing producer directory")?
                    .join("source.cob"),
            )?;
            let main = l400_rpg_frontend::native_cobol::program_main(&source, &prefix);
            let main = main?;
            let main_path = temporary.path().join("entry.c");
            std::fs::write(&main_path, main)?;
            let mut cc = std::process::Command::new(tool("CC", "cc")?);
            cc.args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-pedantic"])
                .arg(&main_path)
                .arg(&output)
                .arg(runtime_library()?);
            if let Some(i) = std::env::var_os("L400_COBOL_INCLUDEDIR") {
                cc.arg("-I").arg(i);
            }
            if let Some(d) = std::env::var_os("L400_COBOL_LIBDIR") {
                cc.arg("-L").arg(d);
            }
            if !cc
                .args(["-lcob", "-ldl", "-lpthread", "-lm", "-o"])
                .arg(&executable)
                .status()?
                .success()
            {
                return Err(
                    "COBSQL2 program link failed; runtime must provide l400_cobsql_run_v1".into(),
                );
            }
        }
    } else {
        let mut command =
            std::process::Command::new(std::env::var_os("COBC").unwrap_or("cobc".into()));
        command
            .env("TMPDIR", temporary.path())
            .arg("-Wall")
            .arg(match args.source_format {
                Format::Free => "-free",
                Format::Fixed => "-fixed",
            })
            .arg(&input)
            .arg("-o")
            .arg(&executable);
        if args.module {
            command.args(["-c", "-A", "-fPIC"]);
        } else {
            command.arg("-x");
        }
        for include in args.include {
            command.arg("-I").arg(include.canonicalize()?);
        }
        for input in args.link {
            command.arg(input.canonicalize()?);
        }
        if !args.module {
            command
                .arg(runtime_library()?)
                .args(["-ldl", "-lpthread", "-lm"]);
        }
        if !command.status()?.success() {
            return Err("COBOL compilation failed; output was not published".into());
        }
    }
    let kind = if args.module {
        NativeArtifact::Module
    } else {
        NativeArtifact::Program
    };
    let file = compiler::open_native_compiler_output(&executable, kind)?;
    if args.module {
        file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    if !l400::compiler::artifact_only_requested() {
        l400::catalog_object(
            &executable,
            if args.module { "*MODULE" } else { "*PGM" },
            Some("CBL"),
            Some(if args.module {
                "COBOL native relocatable"
            } else {
                "COBOL program"
            }),
        )?;
        l400::write_toolchain_manifest(
            &executable,
            "cob400c",
            env!("CARGO_PKG_VERSION"),
            input.to_str(),
        )?;
    }
    let current = executable.symlink_metadata()?;
    let opened = file.metadata()?;
    if !current.is_file()
        || current.nlink() != 1
        || current.mode() & 0o6000 != 0
        || (args.module && current.mode() & 0o777 != 0o600)
        || (current.dev(), current.ino()) != (opened.dev(), opened.ino())
    {
        return Err("Compiler output path changed before publication".into());
    }
    file.sync_all()?;
    std::fs::hard_link(&executable, &args.output)?;
    if let Err(error) = std::fs::File::open(parent).and_then(|directory| directory.sync_all()) {
        return Err(format!("Output published at {}; directory sync failed, preserve the target and inspect: {error}",args.output.display()).into());
    }
    Ok(())
}

fn main() {
    if let Err(error) = compile(Args::parse()) {
        eprintln!("cob400c: {error}");
        std::process::exit(1);
    }
}
