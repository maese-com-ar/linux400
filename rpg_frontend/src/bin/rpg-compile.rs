//! Build the existing pure RPG C ABI as a native archive, without installation.
use l400_rpg_frontend::{Diagnostic, Program};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
};

const HELP: &str = "Usage: rpg-compile --profile free|column --prefix NAME --source FILE --runtime-rlib FILE --dependency-dir DIR --out-dir NEW_DIR [--rustc FILE]
Compile the existing pure RPG-FREE1/RPG-COLUMN1 C ABI to a host static archive.
Rustc and the matching already-built l400-rpg-frontend .rlib/dependency directory
must be provided; no Cargo/downloads/tool installation or program execution.
Writes libNAME.a, NAME.h, NAME.rs, l400_rpg_v1.h, compiler logs and BUILD_OK.
NEW_DIR must not exist. Source/type/argument errors create no output directory.
Compiler failures preserve the new directory/logs without BUILD_OK; no overwrite,
automatic retry, cleanup of user files, object catalog, jobs or runtime service.
Source diagnostics use SOURCE:LINE:COLUMN: error: MESSAGE for known-alias readers.
This artifact is not an installed *PGM/*MODULE. SQL/file-I/O bodies are rejected.
Native link libraries reported by Rustc are in rustc.stderr; same host ABI required.";

#[derive(Debug)]
struct SourceError {
    source: PathBuf,
    diagnostic: Diagnostic,
}
impl std::fmt::Display for SourceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some(report) = self
            .diagnostic
            .compiler_output(&self.source.to_string_lossy())
        {
            f.write_str(&report)
        } else {
            write!(
                f,
                "rpg-compile: {}: {}",
                self.source.display(),
                self.diagnostic
            )
        }
    }
}
impl std::error::Error for SourceError {}

struct Options {
    profile: String,
    prefix: String,
    source: PathBuf,
    runtime: PathBuf,
    dependencies: PathBuf,
    output: PathBuf,
    rustc: OsString,
}

fn options(args: Vec<OsString>) -> Result<Options, String> {
    let mut values = BTreeMap::new();
    let (pairs, remainder) = args.as_chunks::<2>();
    if !remainder.is_empty() {
        return Err("Every option requires one value".into());
    }
    for pair in pairs {
        let key = pair[0].to_str().ok_or("Option names must be text")?;
        if !matches!(
            key,
            "--profile"
                | "--prefix"
                | "--source"
                | "--runtime-rlib"
                | "--dependency-dir"
                | "--out-dir"
                | "--rustc"
        ) {
            return Err(format!("Unknown option {key}"));
        }
        if values.insert(key.to_owned(), pair[1].clone()).is_some() {
            return Err(format!("Repeated option {key}"));
        }
    }
    let mut take = |key| values.remove(key).ok_or_else(|| format!("Missing {key}"));
    let profile = take("--profile")?
        .into_string()
        .map_err(|_| "Profile must be text")?;
    if !matches!(profile.as_str(), "free" | "column") {
        return Err("Profile must be free or column; no format inference".into());
    }
    let prefix = take("--prefix")?
        .into_string()
        .map_err(|_| "Prefix must be text")?;
    let source = take("--source")?.into();
    let runtime = take("--runtime-rlib")?.into();
    let dependencies = take("--dependency-dir")?.into();
    let output = take("--out-dir")?.into();
    let rustc = values.remove("--rustc").unwrap_or_else(|| "rustc".into());
    Ok(Options {
        profile,
        prefix,
        source,
        runtime,
        dependencies,
        output,
        rustc,
    })
}

fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)?
        .write_all(bytes)
}

fn compile(options: Options) -> Result<PathBuf, Box<dyn std::error::Error>> {
    if !fs::metadata(&options.source)?.is_file() {
        return Err("Source must be a regular file".into());
    }
    let mut bytes = Vec::new();
    File::open(&options.source)?
        .take(65537)
        .read_to_end(&mut bytes)?;
    if bytes.len() > 65536 {
        return Err("Source exceeds 65536 bytes".into());
    }
    let source = std::str::from_utf8(&bytes)?;
    let program = if options.profile == "column" {
        Program::compile_fixed(source)
    } else {
        Program::compile(source)
    }
    .map_err(|diagnostic| SourceError {
        source: options.source.clone(),
        diagnostic,
    })?;
    // Prefix and complete layout validation precede any output/compiler action.
    let header = program.c_header(&options.prefix)?;
    let module = program.emit_c_module(&options.prefix)?;
    let runtime = options.runtime.canonicalize()?;
    let dependencies = options.dependencies.canonicalize()?;
    if !fs::metadata(&runtime)?.is_file() || runtime.extension().is_none_or(|x| x != "rlib") {
        return Err("Runtime must be an explicit .rlib file".into());
    }
    if !dependencies.is_dir() {
        return Err("Dependency directory must exist".into());
    }
    // Existing output is always refused, including an empty directory/symlink.
    fs::create_dir(&options.output).map_err(|e| {
        format!(
            "Cannot create new output directory {}: {e}",
            options.output.display()
        )
    })?;
    let output = options.output.canonicalize()?;
    let rust = output.join(format!("{}.rs", options.prefix));
    let archive = output.join(format!("lib{}.a", options.prefix));
    write_new(&rust, module.as_bytes())?;
    write_new(
        &output.join(format!("{}.h", options.prefix)),
        header.as_bytes(),
    )?;
    write_new(
        &output.join("l400_rpg_v1.h"),
        include_bytes!("../../include/l400_rpg_v1.h"),
    )?;
    let stdout = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(output.join("rustc.stdout"))?;
    let stderr = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(output.join("rustc.stderr"))?;
    let mut external = OsString::from("l400_rpg_frontend=");
    external.push(&runtime);
    let mut search = OsString::from("dependency=");
    search.push(&dependencies);
    let status = Command::new(&options.rustc)
        .args(["--edition=2024", "--crate-type=staticlib", "--crate-name"])
        .arg(format!("l400_rpg_{}", options.prefix.to_ascii_lowercase()))
        .args([
            "--emit=link",
            "--print=native-static-libs",
            "-C",
            "opt-level=2",
            "-C",
            "debuginfo=0",
            "-C",
            "strip=debuginfo",
            "-C",
        ])
        .arg(format!("metadata={}", options.prefix))
        .args(["-A", "non_snake_case", "--extern"])
        .arg(external)
        .arg("-L")
        .arg(search)
        .arg(&rust)
        .arg("-o")
        .arg(&archive)
        .stdin(Stdio::null())
        .stdout(stdout)
        .stderr(stderr)
        .status()
        .map_err(|e| {
            format!(
                "Cannot run Rustc: {e}; incomplete build preserved at {}",
                output.display()
            )
        })?;
    if !status.success() {
        return Err(format!(
            "Rustc failed ({status}); incomplete build preserved at {}, see rustc.stderr",
            output.display()
        )
        .into());
    }
    let size = fs::metadata(&archive)?.len();
    if size == 0 {
        return Err("Rustc returned success without a nonempty archive; no BUILD_OK".into());
    }
    // Completion marker only, not an identity/signature or an installed object.
    write_new(&output.join("BUILD_OK"), format!("L400RPGSTATIC1\nPROFILE {}\nPREFIX {}\nABI L400RPGCALL1\nARCHIVE_BYTES {size}\nBUILT_NOT_INSTALLED\n", options.profile, options.prefix).as_bytes())?;
    Ok(archive)
}

fn main() -> ExitCode {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    if args == [OsString::from("--help")] {
        println!("{HELP}");
        return ExitCode::SUCCESS;
    }
    let result = options(args)
        .map_err(|e| -> Box<dyn std::error::Error> { format!("{e}\n{HELP}").into() })
        .and_then(compile);
    match result {
        Ok(archive) => {
            println!("Built native archive {} (not installed)", archive.display());
            ExitCode::SUCCESS
        }
        Err(error) => {
            if error.is::<SourceError>() {
                eprintln!("{error}");
            } else {
                eprintln!("rpg-compile: {error}");
            }
            ExitCode::from(2)
        }
    }
}
