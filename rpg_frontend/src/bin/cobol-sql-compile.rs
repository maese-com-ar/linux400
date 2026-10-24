//! Standalone COBSQL2 producer. Ordinary archive files, never catalog objects.
use l400_rpg_frontend::{
    cobol_sql::CobolSqlProgram,
    native_elf::{NativeArtifact, native_elf},
};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
};

const HELP: &str = "Usage: cobol-sql-compile --prefix NAME --source FILE --out-dir NEW_DIR [--cobc FILE] [--cc FILE] [--ar FILE] [--nm FILE]
Compile the existing COBSQL2 profile to an ordinary host static archive.
Requires existing GnuCOBOL, C compiler, ar and nm; inherits their configured environment.
Emits original/generated COBOL, bridge C, entry/record headers, original COBSQL2
contract, native relocatable objects, archive, compiler logs and final BUILD_OK.
PROGRAM-ID must be an unadorned simple C identifier; no symbol-mangling inference.
The existing ABI1 entry takes the address of a borrowed same-thread context pointer.
No program execution, database/connection, Cargo/download, tool installation,
object registration, services, jobs, permissions or automatic cleanup/retry.
NEW_DIR must not exist. Source errors create no output; build errors keep logs
without BUILD_OK. The artifact still needs a compatible caller and libcob.
ELF/symbol inspection is not complete ABI, musl, installed-runtime or Db2 acceptance.";

struct Options {
    prefix: String,
    source: PathBuf,
    output: PathBuf,
    cobc: OsString,
    cc: OsString,
    ar: OsString,
    nm: OsString,
}
fn tool_path(value: OsString) -> Result<OsString, std::io::Error> {
    let path = Path::new(&value);
    if path.is_relative() && path.components().count() > 1 {
        Ok(std::env::current_dir()?.join(path).into_os_string())
    } else {
        Ok(value)
    }
}
fn options(args: Vec<OsString>) -> Result<Options, String> {
    let (pairs, tail) = args.as_chunks::<2>();
    if !tail.is_empty() {
        return Err("Every option requires one value".into());
    }
    let mut values = BTreeMap::new();
    for pair in pairs {
        let key = pair[0].to_str().ok_or("Option names must be text")?;
        if !matches!(
            key,
            "--prefix" | "--source" | "--out-dir" | "--cobc" | "--cc" | "--ar" | "--nm"
        ) {
            return Err(format!("Unknown option {key}"));
        }
        if pair[1].is_empty() || values.insert(key.to_owned(), pair[1].clone()).is_some() {
            return Err(format!("Empty/repeated option {key}"));
        }
    }
    let mut required = |name| values.remove(name).ok_or_else(|| format!("Missing {name}"));
    let prefix = required("--prefix")?
        .into_string()
        .map_err(|_| "Prefix must be text")?;
    let source = required("--source")?.into();
    let output = required("--out-dir")?.into();
    let mut options = Options {
        prefix,
        source,
        output,
        cobc: values
            .remove("--cobc")
            .or_else(|| std::env::var_os("L400_COBOL_COMPILER"))
            .unwrap_or_else(|| "cobc".into()),
        cc: values
            .remove("--cc")
            .or_else(|| std::env::var_os("CC"))
            .unwrap_or_else(|| "cc".into()),
        ar: values
            .remove("--ar")
            .or_else(|| std::env::var_os("AR"))
            .unwrap_or_else(|| "ar".into()),
        nm: values
            .remove("--nm")
            .or_else(|| std::env::var_os("NM"))
            .unwrap_or_else(|| "nm".into()),
    };
    for tool in [
        &mut options.cobc,
        &mut options.cc,
        &mut options.ar,
        &mut options.nm,
    ] {
        *tool = tool_path(tool.clone()).map_err(|e| e.to_string())?;
    }
    Ok(options)
}
fn write_new(path: &Path, bytes: impl AsRef<[u8]>) -> std::io::Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(bytes.as_ref())?;
    file.sync_all()
}
fn read_bounded(path: &Path, maximum: usize) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(maximum as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > maximum {
        return Err(std::io::Error::other(
            "Build artifact exceeds inspection limit",
        ));
    }
    Ok(bytes)
}
fn tool(
    command: &mut Command,
    output: &Path,
    name: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let stdout = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(output.join(format!("{name}.stdout")))?;
    let stderr = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(output.join(format!("{name}.stderr")))?;
    let status = command
        .current_dir(output)
        .env("TMPDIR", output)
        .stdin(Stdio::null())
        .stdout(stdout)
        .stderr(stderr)
        .status()?;
    if !status.success() {
        return Err(format!(
            "{name} failed ({status}); inspect {} without retrying/overwriting it",
            output.display()
        )
        .into());
    }
    Ok(())
}
fn inspect_object(
    output: &Path,
    name: &str,
    entry: &str,
    nm: &OsString,
) -> Result<(), Box<dyn std::error::Error>> {
    let object = output.join(format!("{name}.o"));
    if !native_elf(
        &read_bounded(&object, 16 * 1024 * 1024)?,
        NativeArtifact::Module,
    ) {
        return Err(format!("{name} is not a host ELF64 little-endian relocatable").into());
    }
    tool(
        Command::new(nm)
            .args(["--format=posix", "--defined-only", "--extern-only"])
            .arg(&object),
        output,
        &format!("nm-{name}"),
    )?;
    let symbols = String::from_utf8(read_bounded(
        &output.join(format!("nm-{name}.stdout")),
        1024 * 1024,
    )?)?;
    if !symbols.lines().any(|line| {
        let mut fields = line.split_whitespace();
        fields.next() == Some(entry) && fields.next() == Some("T")
    }) {
        return Err(format!("{name} does not define the expected native function {entry}; no symbol-mangling inference").into());
    }
    Ok(())
}
fn compile(options: Options) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let source = options.source.canonicalize()?;
    let original = String::from_utf8(read_bounded(&source, 65536)?)?;
    let source_error = |error: l400_rpg_frontend::Diagnostic| {
        error
            .compiler_output(&source.to_string_lossy())
            .unwrap_or_else(|| format!("{}: {error}", source.display()))
    };
    let program = CobolSqlProgram::precompile(&original, &options.prefix).map_err(source_error)?;
    let entry = program.c_entry_symbol().map_err(source_error)?;
    let header = program.c_header().map_err(source_error)?;
    let namespace = options.prefix.to_ascii_lowercase().replace('-', "_");
    let record_header = program.record().c_header(&format!("{namespace}_hosts"))?;
    let parent = options
        .output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .canonicalize()?;
    let leaf = options
        .output
        .file_name()
        .ok_or("NEW_DIR requires a final directory name")?;
    let output = parent.join(leaf);
    // Atomic create, no overwrite or cleanup of existing paths/user work.
    fs::DirBuilder::new().mode(0o700).create(&output)?;
    write_new(&output.join("source.cob"), &original)?;
    write_new(&output.join("program.cob"), program.generated_source())?;
    write_new(&output.join("bridge.c"), program.c_source())?;
    write_new(&output.join(format!("{namespace}.h")), header)?;
    write_new(&output.join(format!("{namespace}_hosts.h")), record_header)?;
    write_new(
        &output.join("l400_format_v1.h"),
        include_str!("../../../format_bindings/include/l400_format_v1.h"),
    )?;
    write_new(
        &output.join(format!("{namespace}.contract")),
        program.contract(),
    )?;
    tool(
        Command::new(&options.cobc)
            .args(["-free", "-Wall", "-Wextra", "-Werror", "-c"])
            .arg(output.join("program.cob"))
            .arg("-o")
            .arg(output.join("program.o")),
        &output,
        "cobc",
    )?;
    tool(
        Command::new(&options.cc)
            .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-pedantic", "-c"])
            .arg(output.join("bridge.c"))
            .arg("-o")
            .arg(output.join("bridge.o")),
        &output,
        "cc",
    )?;
    inspect_object(&output, "program", entry, &options.nm)?;
    inspect_object(
        &output,
        "bridge",
        &format!("{namespace}_sql_step"),
        &options.nm,
    )?;
    let archive = output.join(format!("lib{namespace}.a"));
    tool(
        Command::new(&options.ar)
            .arg("crs")
            .arg(&archive)
            .args([output.join("program.o"), output.join("bridge.o")]),
        &output,
        "ar",
    )?;
    if read_bounded(&archive, 64 * 1024 * 1024)?.get(..8) != Some(b"!<arch>\n") {
        return Err("Archiver did not produce a static archive".into());
    }
    tool(
        Command::new(&options.ar).arg("t").arg(&archive),
        &output,
        "ar-members",
    )?;
    let members = String::from_utf8(read_bounded(&output.join("ar-members.stdout"), 4096)?)?;
    if members.lines().collect::<Vec<_>>() != ["program.o", "bridge.o"] {
        return Err("Archive members differ from the two inspected objects".into());
    }
    write_new(
        &output.join("BUILD_OK"),
        format!(
            "L400COBSQL2-NATIVE1\nprefix={}\nentry={entry}\nentry_parameter=address-of-context-pointer\ncontext_abi=1\narchive=lib{namespace}.a\nrequires=compatible-libcob-and-caller-supplied-context\nnot_installed=true\n",
            options.prefix
        ),
    )?;
    Ok(output)
}
fn main() -> ExitCode {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    if args == [OsString::from("--help")] {
        println!("{HELP}");
        return ExitCode::SUCCESS;
    }
    match options(args)
        .map_err(|error| -> Box<dyn std::error::Error> { error.into() })
        .and_then(compile)
    {
        Ok(output) => {
            println!(
                "BUILD_OK {} (archive only; not installed)",
                output.display()
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("cobol-sql-compile: {error}");
            ExitCode::from(2)
        }
    }
}
