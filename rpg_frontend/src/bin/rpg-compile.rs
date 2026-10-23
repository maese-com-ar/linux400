//! Build the existing pure RPG C ABI as a native archive, without installation.
use l400_rpg_frontend::{
    Diagnostic, Program,
    native::entry::Bindings,
    native_elf::{NativeArtifact, native_elf},
};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
};

const HELP: &str = "Usage: rpg-compile --profile free|column --prefix NAME --source FILE --runtime-rlib FILE --dependency-dir DIR --out-dir NEW_DIR [--rustc FILE] [--artifact archive|entry-object] [--parameters NAME,NAME] [--results NAME,NAME]
Compile the existing pure RPG-FREE1/RPG-COLUMN1 C ABI to a host static archive.
entry-object emits NAME.entry.o with explicit argv/result bindings and existing
Linux/400 FFI declarations; this is unlinked, never executed or installed.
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Artifact {
    Archive,
    EntryObject,
}
struct Built {
    path: PathBuf,
    description: &'static str,
}
struct Options {
    profile: String,
    prefix: String,
    source: PathBuf,
    runtime: PathBuf,
    dependencies: PathBuf,
    output: PathBuf,
    rustc: OsString,
    artifact: Artifact,
    parameters: Vec<String>,
    results: Vec<String>,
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
                | "--artifact"
                | "--parameters"
                | "--results"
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
    let artifact_name = values
        .remove("--artifact")
        .unwrap_or_else(|| "archive".into())
        .into_string()
        .map_err(|_| "Artifact kind must be text")?;
    let artifact = match artifact_name.as_str() {
        "archive" => Artifact::Archive,
        "entry-object" => Artifact::EntryObject,
        _ => return Err("Artifact must be archive or entry-object".into()),
    };
    if artifact == Artifact::Archive
        && (values.contains_key("--parameters") || values.contains_key("--results"))
    {
        return Err("Entry bindings require --artifact entry-object".into());
    }
    let mut names = |key| -> Result<Vec<String>, String> {
        let text = values
            .remove(key)
            .unwrap_or_default()
            .into_string()
            .map_err(|_| "Entry binding names must be text")?;
        Ok(if text.is_empty() {
            vec![]
        } else {
            text.split(',').map(str::to_owned).collect()
        })
    };
    let parameters = names("--parameters")?;
    let results = names("--results")?;
    Ok(Options {
        profile,
        prefix,
        source,
        runtime,
        dependencies,
        output,
        rustc,
        artifact,
        parameters,
        results,
    })
}

fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)?
        .write_all(bytes)
}

fn compile(options: Options) -> Result<Built, Box<dyn std::error::Error>> {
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
    let parameters = options
        .parameters
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>();
    let results = options
        .results
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>();
    let bindings = Bindings::for_program(&program, &parameters, &results)?;
    let module = match options.artifact {
        Artifact::Archive => program.emit_c_module(&options.prefix)?,
        Artifact::EntryObject => {
            program.emit_entry_module(&options.prefix, &parameters, &results)?
        }
    };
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
    let archive = output.join(match options.artifact {
        Artifact::Archive => format!("lib{}.a", options.prefix),
        Artifact::EntryObject => format!("{}.entry.o", options.prefix),
    });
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
    let mut command = Command::new(&options.rustc);
    command.args(match options.artifact {
        Artifact::Archive => [
            "--crate-type=staticlib",
            "--emit=link",
            "--print=native-static-libs",
        ]
        .as_slice(),
        Artifact::EntryObject => ["--crate-type=bin", "--emit=obj"].as_slice(),
    });
    let status = command
        .args(["--edition=2024", "--crate-name"])
        .arg(format!("l400_rpg_{}", options.prefix.to_ascii_lowercase()))
        .args([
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
        return Err("Rustc returned success without a nonempty artifact; no BUILD_OK".into());
    }
    if options.artifact == Artifact::EntryObject {
        if size > 16 * 1024 * 1024 {
            return Err("Entry object exceeds16MiB; no BUILD_OK".into());
        }
        let mut header = [0; 64];
        File::open(&archive)?.read_exact(&mut header)?;
        if !native_elf(&header, NativeArtifact::Module) {
            return Err(
                "Compiler output is not a supported native ELF relocatable; no BUILD_OK".into(),
            );
        }
    }
    // Completion marker only, not an identity/signature or an installed object.
    let marker = match options.artifact {
        Artifact::Archive => format!(
            "L400RPGSTATIC1\nPROFILE {}\nPREFIX {}\nABI L400RPGCALL1\nARCHIVE_BYTES {size}\nBUILT_NOT_INSTALLED\n",
            options.profile, options.prefix
        ),
        Artifact::EntryObject => format!(
            "L400RPGENTRYOBJ1\nPROFILE {}\nPREFIX {}\nABI L400RPGCALL1\nENTRY L400RPGARGV1\nPARAMETERS {}\nRESULTS {}\nOBJECT_BYTES {size}\nBUILT_NOT_LINKED_OR_INSTALLED\n",
            options.profile,
            options.prefix,
            bindings.parameter_names().collect::<Vec<_>>().join(","),
            bindings.result_names().collect::<Vec<_>>().join(",")
        ),
    };
    write_new(&output.join("BUILD_OK"), marker.as_bytes())?;
    Ok(Built {
        path: archive,
        description: if options.artifact == Artifact::Archive {
            "archive (not installed)"
        } else {
            "program-entry object (not linked or installed)"
        },
    })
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
        Ok(built) => {
            println!(
                "Built native {}: {}",
                built.description,
                built.path.display()
            );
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
