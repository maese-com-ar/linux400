//! Shared COBSQL2 native producer used by standalone tooling and cob400c.
//! Ordinary build files only; no catalog, connection, activation or execution.
use crate::{
    cobol_sql::CobolSqlProgram,
    native_elf::{NativeArtifact, native_elf},
};
use std::{
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
pub struct Options {
    pub prefix: String,
    pub source: PathBuf,
    pub output: PathBuf,
    pub cobc: OsString,
    pub cc: OsString,
    pub ar: OsString,
    pub nm: OsString,
}
pub(crate) fn write_new(path: &Path, bytes: impl AsRef<[u8]>) -> std::io::Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(bytes.as_ref())?;
    file.sync_all()
}
pub(crate) fn read_bounded(path: &Path, maximum: usize) -> std::io::Result<Vec<u8>> {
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
pub(crate) fn tool(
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
        let details = read_bounded(&output.join(format!("{name}.stderr")), 128 * 1024)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_else(|e| format!("Diagnostics unavailable: {e}"));
        return Err(format!(
            "{name} failed ({status}):\n{details}\nBuild directory: {}",
            output.display()
        )
        .into());
    }
    Ok(())
}
pub(crate) fn inspect_object(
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
pub fn compile(options: Options) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let source = options.source.canonicalize()?;
    let original = String::from_utf8(read_bounded(&source, 65536)?)?;
    let source_error = |error: crate::Diagnostic| {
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
        include_str!("../../format_bindings/include/l400_format_v1.h"),
    )?;
    write_new(
        &output.join(format!("{namespace}.contract")),
        program.contract(),
    )?;
    tool(
        Command::new(&options.cobc)
            .args(["-free", "-Wall", "-Wextra", "-Werror", "-c", "-A", "-fPIC"])
            .arg(output.join("program.cob"))
            .arg("-o")
            .arg(output.join("program.o")),
        &output,
        "cobc",
    )?;
    tool(
        Command::new(&options.cc)
            .args([
                "-std=c11",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-pedantic",
                "-fPIC",
                "-c",
            ])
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

/// Combine both producer objects into one native relocatable for --module.
/// The caller still owns libcob initialization and the same-thread ABI1 context.
pub fn compile_module(options: Options) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let cc = options.cc.clone();
    let nm = options.nm.clone();
    let original_prefix = options.prefix.clone();
    let prefix = options.prefix.to_ascii_lowercase().replace('-', "_");
    let output = compile(options)?;
    tool(
        Command::new(cc)
            .args(["-r", "-nostdlib"])
            .args([output.join("program.o"), output.join("bridge.o")])
            .arg("-o")
            .arg(output.join("module.o")),
        &output,
        "module-link",
    )?;
    let original = String::from_utf8(read_bounded(&output.join("source.cob"), 65536)?)?;
    let program = CobolSqlProgram::precompile(&original, &original_prefix)?;
    inspect_object(&output, "module", program.c_entry_symbol()?, &nm)?;
    // Also require the bridge in the combined object, not an unresolved archive member.
    let symbols = String::from_utf8(read_bounded(&output.join("nm-module.stdout"), 1024 * 1024)?)?;
    let expected = format!("{prefix}_sql_step");
    if !symbols.lines().any(|line| {
        let mut f = line.split_whitespace();
        f.next() == Some(expected.as_str()) && f.next() == Some("T")
    }) {
        return Err("Combined COBSQL2 module lacks its bridge".into());
    }
    write_new(
        &output.join("MODULE_OK"),
        b"COBSQL2 ABI1 borrowed-context relocatable; not a program\n",
    )?;
    Ok(output.join("module.o"))
}

/// Main for the existing ABI1 COBSQL2 entry. It borrows the inherited job channel;
/// it does not accept an endpoint, credentials, parameters or a substitute driver.
pub fn program_main(source: &str, prefix: &str) -> Result<String, crate::Diagnostic> {
    use std::fmt::Write;
    let p = CobolSqlProgram::precompile(source, prefix)?;
    let entry = p.c_entry_symbol()?;
    let mut out = p.c_header()?;
    out.push_str("\n#include <stddef.h>\n#include <stdio.h>\n#include <libcob.h>\nextern int l400_cobsql_run_v1(const uint8_t*,size_t,const uint8_t*,size_t,int (*)(const l400_cobsql_context_v1 **));\nextern void l400_clear_status(void);\nextern void l400_set_status_cpf(const char*);\nextern uint32_t l400_finish_program(void);\nstatic const uint8_t l400_source[]={");
    for b in source.bytes() {
        write!(out, "{b},").unwrap();
    }
    out.push_str("};\nstatic const uint8_t l400_prefix[]={");
    for b in prefix.bytes() {
        write!(out, "{b},").unwrap();
    }
    writeln!(out,"}};\nint main(int argc,char **argv){{\n l400_clear_status();\n if(argc!=1){{fputs(\"COBSQL2 entry does not declare CALL parameters\\n\",stderr);l400_set_status_cpf(\"CPF0006\");return (int)l400_finish_program();}}\n cob_init(argc,argv);\n int result=l400_cobsql_run_v1(l400_source,sizeof(l400_source),l400_prefix,sizeof(l400_prefix),{entry});\n uint32_t status=l400_finish_program();\n return result!=0?result:(int)status;\n}}").unwrap();
    Ok(out)
}
