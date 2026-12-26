//! Native RPG artifact producer. No object catalog, service, installed CALL or execution.
use l400_rpg_frontend::native_elf::{NativeArtifact, native_elf};
use l400_source_tools::{
    build::Revision,
    compiler::{EntrySpec, Error, MAX_BINDINGS},
};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt},
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

const HELP:&str="Usage: rpg400c --mode capture --input FILE --profile free|column|records --prefix NAME --parameters NAME,NAME --results NAME,NAME
       rpg400c --input FILE --output NEW_FILE --bindings FILE --frontend-rlib FILE --frontend-dependencies DIR --frontend-sha256 HEX --runtime-rlib FILE --runtime-dependencies DIR --runtime-sha256 HEX [--rustc FILE] [--prtf-config FILE | --record-config FILE | --job-debug L400RPGDBG1]
       rpg400c --mode srvpgm --input FILE --output NEW_FILE --service-config FILE --service-compiler SRV400C --frontend-rlib FILE --frontend-dependencies DIR --frontend-sha256 HEX --rustc FILE
srvpgm delegates only artifact compilation to the explicit project service compiler; no activation.
capture prints canonical source-SHA256-bound L400RPGARGV1 options. Use - for empty lists.
Default mode produces a final host ELF using actual matching Rust crates and existing FFI.
Libraries are explicit SHA256-pinned inputs; Rustc checks compiler/crate metadata and signatures.
No download, substitute runtime, catalog/permission assignment or program execution.
Existing output is refused. Compiler failures preserve only the new private workspace/logs.
Success emits ordinary compiler bytes, not an installed/accepted *PGM or *MODULE.";

fn text(
    options: &BTreeMap<String, OsString>,
    key: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    options
        .get(key)
        .ok_or_else(|| format!("Missing {key}"))?
        .clone()
        .into_string()
        .map_err(|_| format!("{key} must be text").into())
}
fn names(s: &str) -> Vec<&str> {
    if s == "-" {
        vec![]
    } else {
        s.split(',').collect()
    }
}
fn path(
    options: &BTreeMap<String, OsString>,
    key: &str,
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    Ok(options
        .get(key)
        .ok_or_else(|| format!("Missing {key}"))?
        .into())
}
fn read(path: &Path, limit: usize) -> Result<String, Box<dyn std::error::Error>> {
    if !fs::metadata(path)?.is_file() {
        return Err("Input must be a regular file".into());
    }
    let mut bytes = vec![];
    File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err("Input exceeds byte bound".into());
    }
    Ok(String::from_utf8(bytes)?)
}
fn library(path: &Path, expected: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let expected = Revision::from_hex(expected)?;
    let p = path.canonicalize()?;
    let m = fs::metadata(&p)?;
    if !m.is_file()
        || m.len() == 0
        || m.len() > 512 * 1024 * 1024
        || p.extension().is_none_or(|s| s != "rlib")
    {
        return Err("Library must be an explicit nonempty rlib up to512MiB".into());
    }
    let mut file = File::open(&p)?;
    let mut hash = Sha256::new();
    let mut buffer = [0; 65536];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    let actual = hash
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    if actual != expected.hex() {
        return Err(format!("Library SHA256 differs: {}", p.display()).into());
    }
    Ok(p)
}
fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)?
        .write_all(bytes)
}
fn private_directory(parent: &Path) -> std::io::Result<PathBuf> {
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(std::io::Error::other)?
        .as_nanos();
    for attempt in 0..16 {
        let p = parent.join(format!(".rpg400c-{}-{time}-{attempt}", std::process::id()));
        match fs::DirBuilder::new().mode(0o700).create(&p) {
            Ok(()) => return Ok(p),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::other(
        "Cannot allocate new private compiler workspace",
    ))
}
fn run(options: &BTreeMap<String, OsString>) -> Result<String, Box<dyn std::error::Error>> {
    let input = path(options, "--input")?;
    let source = read(&input, 65536)?;
    let mode = match options.get("--mode") {
        Some(s) => s.to_str().ok_or("Mode must be text")?,
        None => "program",
    };
    let required: &[&str] = match mode {
        "srvpgm" => {
            let required = [
                "--input",
                "--output",
                "--service-config",
                "--service-compiler",
                "--frontend-rlib",
                "--frontend-dependencies",
                "--frontend-sha256",
                "--rustc",
            ];
            if required.iter().any(|k| !options.contains_key(*k))
                || options
                    .keys()
                    .any(|k| k != "--mode" && !required.contains(&k.as_str()))
            {
                return Err("srvpgm requires explicit config, service compiler, frontend rlib/dependencies/SHA and Rustc; no program options".into());
            }
            let frontend = library(
                &path(options, "--frontend-rlib")?,
                &text(options, "--frontend-sha256")?,
            )?;
            let mut c = Command::new(path(options, "--service-compiler")?);
            c.args(["--language", "rpg"]);
            for (from, to) in [
                ("--input", "--input"),
                ("--output", "--output"),
                ("--service-config", "--config"),
                ("--frontend-dependencies", "--frontend-dependencies"),
                ("--frontend-sha256", "--frontend-sha256"),
                ("--rustc", "--rustc"),
            ] {
                c.arg(to).arg(options.get(from).unwrap());
            }
            c.arg("--frontend-rlib")
                .arg(frontend)
                .env("L400_TOOLCHAIN_ARTIFACT_ONLY", "1");
            let result = c.output()?;
            if !result.status.success() {
                return Err(format!(
                    "RPG service package compiler failed: {}",
                    String::from_utf8_lossy(&result.stderr)
                )
                .into());
            }
            return Ok(String::from_utf8(result.stdout)?);
        }
        "capture" => &[
            "--input",
            "--profile",
            "--prefix",
            "--parameters",
            "--results",
        ],
        "program" => &[
            "--input",
            "--output",
            "--bindings",
            "--frontend-rlib",
            "--frontend-dependencies",
            "--frontend-sha256",
            "--runtime-rlib",
            "--runtime-dependencies",
            "--runtime-sha256",
        ],
        _ => return Err("Mode must be capture or program".into()),
    };
    if required.iter().any(|k| !options.contains_key(*k))
        || options.keys().any(|k| {
            !required.contains(&k.as_str())
                && k != "--mode"
                && !(mode == "program"
                    && matches!(
                        k.as_str(),
                        "--rustc" | "--prtf-config" | "--record-config" | "--job-debug"
                    ))
        })
    {
        return Err(HELP.into());
    }
    if mode == "capture" {
        let parameters = text(options, "--parameters")?;
        let results = text(options, "--results")?;
        return Ok(EntrySpec::capture(
            &source,
            &text(options, "--profile")?,
            &text(options, "--prefix")?,
            &names(&parameters),
            &names(&results),
        )?
        .manifest());
    }
    let spec = EntrySpec::from_manifest(&read(&path(options, "--bindings")?, MAX_BINDINGS)?)?;
    if options.contains_key("--prtf-config") && options.contains_key("--record-config") {
        return Err("Report and record profiles are mutually exclusive".into());
    }
    let module = if options.contains_key("--job-debug") {
        if options.contains_key("--prtf-config")
            || options.contains_key("--record-config")
            || text(options, "--job-debug")? != l400_rpg_frontend::native::inspection::PROTOCOL
        {
            return Err("Job debugging requires an ordinary RPG entry and L400RPGDBG1".into());
        }
        spec.instrumented_module(&source)?
    } else if options.contains_key("--record-config") {
        let config = l400_rpg_frontend::record_program::Config::decode(
            read(
                &path(options, "--record-config")?,
                l400_rpg_frontend::record_program::MAX_CONFIG,
            )?
            .as_bytes(),
        )?;
        spec.record_module(&source, &config)?
    } else if options.contains_key("--prtf-config") {
        let config = l400_rpg_frontend::report::Config::decode(
            read(&path(options, "--prtf-config")?, 65536)?.as_bytes(),
        )?;
        spec.report_module(&source, &config)?
    } else {
        spec.linked_module(&source)?
    };
    let output = path(options, "--output")?;
    match output.symlink_metadata() {
        Ok(_) => return Err("Output already exists; no replacement attempted".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(e.into()),
    }
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .canonicalize()?;
    let output = parent.join(output.file_name().ok_or("Output filename required")?);
    let frontend = library(
        &path(options, "--frontend-rlib")?,
        &text(options, "--frontend-sha256")?,
    )?;
    let runtime = library(
        &path(options, "--runtime-rlib")?,
        &text(options, "--runtime-sha256")?,
    )?;
    let dirs = [
        path(options, "--frontend-dependencies")?.canonicalize()?,
        path(options, "--runtime-dependencies")?.canonicalize()?,
    ];
    if dirs.iter().any(|p| !p.is_dir()) {
        return Err("Explicit dependency directories required".into());
    }
    let rustc = options
        .get("--rustc")
        .cloned()
        .unwrap_or_else(|| "rustc".into());
    let work = private_directory(&parent)?;
    let outcome = (|| -> Result<(), Box<dyn std::error::Error>> {
        let generated = work.join("entry.rs");
        let program = work.join("program");
        write_new(&generated, module.as_bytes())?;
        write_new(&work.join("entry.bindings"), spec.manifest().as_bytes())?;
        let stdout = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(work.join("rustc.stdout"))?;
        let stderr = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(work.join("rustc.stderr"))?;
        let mut command = Command::new(&rustc);
        command.args([
            "--edition=2024",
            "--crate-type=bin",
            "--crate-name",
            "l400_rpg_program",
            "--emit=link",
            "-C",
            "panic=abort",
            "-C",
            "opt-level=2",
            "-C",
            "debuginfo=0",
            "-C",
            "strip=debuginfo",
            "-A",
            "non_snake_case",
        ]);
        for (name, p) in [("l400_rpg_frontend", frontend), ("l400", runtime)] {
            let mut arg = OsString::from(format!("{name}="));
            arg.push(p);
            command.arg("--extern").arg(arg);
        }
        for p in dirs {
            let mut arg = OsString::from("dependency=");
            arg.push(p);
            command.arg("-L").arg(arg);
        }
        let status = command
            .arg(&generated)
            .arg("-o")
            .arg(&program)
            .stdin(Stdio::null())
            .stdout(stdout)
            .stderr(stderr)
            .status()?;
        if !status.success() {
            return Err(
                format!("Rustc compilation/link failed ({status}); inspect rustc.stderr").into(),
            );
        }
        let metadata = program.symlink_metadata()?;
        if !metadata.is_file()
            || metadata.nlink() != 1
            || metadata.mode() & 0o6000 != 0
            || metadata.mode() & 0o111 == 0
            || !(64..=128 * 1024 * 1024).contains(&metadata.len())
        {
            return Err("Compiler output is not a bounded ordinary native executable".into());
        }
        let mut file = File::open(&program)?;
        let mut header = [0; 64];
        file.read_exact(&mut header)?;
        if !native_elf(&header, NativeArtifact::Program) {
            return Err("Compiler output is not a supported final ELF program".into());
        }
        file.sync_all()?;
        fs::hard_link(&program, &output)?; // No replacement; installed catalog never touched.
        Ok(())
    })();
    if let Err(e) = outcome {
        return Err(format!(
            "{e}; new compiler workspace preserved at {}",
            work.display()
        )
        .into());
    }
    // Every compiler process finished; remove only this owned workspace.
    if let Err(e) = fs::remove_dir_all(&work) {
        return Err(format!("Output exists at {}; private workspace cleanup failed: {e}; preserve output and inspect, do not retry",output.display()).into());
    }
    if let Err(e) = File::open(&parent).and_then(|f| f.sync_all()) {
        return Err(format!("Output exists at {}; directory sync failed: {e}; preserve output and inspect, do not retry",output.display()).into());
    }
    Ok(format!(
        "ELF emitted: {} (not installed or executed)\n",
        output.display()
    ))
}
fn main() -> ExitCode {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    if args == [OsString::from("--help")] {
        println!("{HELP}");
        return ExitCode::SUCCESS;
    }
    let mut options = BTreeMap::new();
    let (pairs, remainder) = args.as_chunks::<2>();
    if !remainder.is_empty() {
        eprintln!("{HELP}");
        return ExitCode::from(2);
    }
    for pair in pairs {
        let Some(key) = pair[0].to_str() else {
            eprintln!("Options must be text");
            return ExitCode::from(2);
        };
        if options.insert(key.to_owned(), pair[1].clone()).is_some() {
            eprintln!("Repeated option {key}");
            return ExitCode::from(2);
        }
    }
    match run(&options) {
        Ok(text) => match std::io::stdout().lock().write_all(text.as_bytes()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("rpg400c: output write failed: {e}");
                ExitCode::from(2)
            }
        },
        Err(e) => {
            if let Some(Error::Source(d)) = e.downcast_ref::<Error>()
                && let Some(alias) = options.get("--input")
                && let Some(report) = d.compiler_output(&alias.to_string_lossy())
            {
                eprintln!("{report}");
                return ExitCode::from(2);
            }
            eprintln!("rpg400c: {e}");
            ExitCode::from(2)
        }
    }
}
