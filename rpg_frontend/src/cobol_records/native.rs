//! Produces inspected host relocatable modules only; never installs or runs them.
use super::*;
use crate::native_cobol::{Options, inspect_object, read_bounded, tool, write_new};
use std::{fs, os::unix::fs::DirBuilderExt, path::PathBuf, process::Command};
pub fn compile(options: Options, config: Config) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let source = options.source.canonicalize()?;
    let original = String::from_utf8(read_bounded(&source, 65536)?)?;
    let program = Program::compile(&original, config)?;
    let parent = options
        .output
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .canonicalize()?;
    let out = parent.join(
        options
            .output
            .file_name()
            .ok_or("New output directory required")?,
    );
    fs::DirBuilder::new().mode(0o700).create(&out)?;
    write_new(&out.join("source.cob"), original)?;
    write_new(&out.join("program.cob"), program.generated_source())?;
    write_new(&out.join("bridge.c"), program.c_source())?;
    write_new(&out.join("record.contract"), program.contract())?;
    tool(
        Command::new(&options.cobc)
            .args(["-free", "-Wall", "-Wextra", "-Werror", "-c", "-A", "-fPIC"])
            .arg(out.join("program.cob"))
            .arg("-o")
            .arg(out.join("program.o")),
        &out,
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
            .arg(out.join("bridge.c"))
            .arg("-o")
            .arg(out.join("bridge.o")),
        &out,
        "cc",
    )?;
    inspect_object(&out, "program", &program.entry(), &options.nm)?;
    inspect_object(
        &out,
        "bridge",
        &format!("l400_cobrec_{}_step", program.entry),
        &options.nm,
    )?;
    tool(
        Command::new(&options.cc)
            .args(["-r", "-nostdlib"])
            .args([out.join("program.o"), out.join("bridge.o")])
            .arg("-o")
            .arg(out.join("module.o")),
        &out,
        "module-link",
    )?;
    inspect_object(&out, "module", &program.entry(), &options.nm)?;
    let symbols = String::from_utf8(read_bounded(&out.join("nm-module.stdout"), 1024 * 1024)?)?;
    for suffix in ["step", "finish"] {
        let wanted = format!("l400_cobrec_{}_{}", program.entry, suffix);
        if !symbols.lines().any(|s| {
            let mut words = s.split_whitespace();
            words.next() == Some(wanted.as_str()) && words.next() == Some("T")
        }) {
            return Err("Combined COBREC1 module is missing a complete inspected bridge".into());
        }
    }
    if let Some(sql) = program.sql() {
        let wanted = format!("{}_sql_step", sql.prefix().to_ascii_lowercase());
        if !symbols
            .lines()
            .any(|s| s.split_whitespace().take(2).eq([wanted.as_str(), "T"]))
        {
            return Err("Combined module lacks SQL bridge".into());
        }
    }
    write_new(
        &out.join("MODULE_OK"),
        format!(
            "{} native DISPLAY record module; caller context ABI{}; no installation\n",
            program.config().version,
            program.abi_version()
        ),
    )?;
    Ok(out.join("module.o"))
}
