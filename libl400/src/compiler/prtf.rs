//! PRTFPGM1 artifact producer. Ordinary compile/link only, never execute or catalog.
use crate::report_spool::program::{Config, MAX_CONFIG_BYTES};
use std::{
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
fn invalid(e: impl ToString) -> io::Error {
    io::Error::other(e.to_string())
}
fn read(path: &Path, maximum: usize) -> io::Result<Vec<u8>> {
    let f = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let before = f.metadata()?;
    if !before.is_file() || before.nlink() != 1 || before.len() > maximum as u64 {
        return Err(invalid(
            "Bounded regular single-link source/config required",
        ));
    }
    let mut bytes = vec![];
    (&f).take(maximum as u64 + 1).read_to_end(&mut bytes)?;
    let after = f.metadata()?;
    if bytes.len() > maximum
        || before.len() != after.len()
        || before.mtime() != after.mtime()
        || before.mtime_nsec() != after.mtime_nsec()
        || before.ctime() != after.ctime()
        || before.ctime_nsec() != after.ctime_nsec()
    {
        return Err(invalid("Source/config changed during read"));
    }
    Ok(bytes)
}
pub fn read_config(path: &Path) -> io::Result<Config> {
    Config::decode(&read(path, MAX_CONFIG_BYTES)?)
}
fn write(path: &Path, bytes: impl AsRef<[u8]>) -> io::Result<()> {
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    f.write_all(bytes.as_ref())?;
    f.sync_all()
}
fn tool(name: &str, default: &str) -> io::Result<std::ffi::OsString> {
    let value = std::env::var_os(name).unwrap_or_else(|| default.into());
    let p = Path::new(&value);
    Ok(if p.is_relative() && p.components().count() > 1 {
        std::env::current_dir()?.join(p).into_os_string()
    } else {
        value
    })
}
fn run(command: &mut Command, dir: &Path, label: &str) -> io::Result<String> {
    let out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(dir.join(format!("{label}.stdout")))?;
    let err = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(dir.join(format!("{label}.stderr")))?;
    let status = command
        .current_dir(dir)
        .env("TMPDIR", dir)
        .stdin(Stdio::null())
        .stdout(Stdio::from(out))
        .stderr(Stdio::from(err))
        .status()?;
    let stderr =
        String::from_utf8_lossy(&read(&dir.join(format!("{label}.stderr")), 131072)?).into_owned();
    if !status.success() {
        return Err(invalid(format!("{label} failed ({status}): {stderr}")));
    }
    String::from_utf8(read(&dir.join(format!("{label}.stdout")), 131072)?).map_err(invalid)
}
/// New private subdirectory is retained by caller through inspection. No installed
/// main execution, Worker, owner/authority import or publication occurs here.
pub fn compile(
    config: &Config,
    source: &Path,
    private: &Path,
    runtime: &Path,
    cobol: bool,
) -> io::Result<PathBuf> {
    if config.rpg.is_some() {
        return Err(invalid("PRTFPGM2 requires rpg400c, not C/COBOL"));
    }
    let (model, plan) = config.validate()?;
    let canonical = config.encode()?;
    let original = read(source, 65536)?;
    std::str::from_utf8(&original).map_err(invalid)?;
    if original.contains(&0) {
        return Err(invalid("Source contains NUL"));
    }
    let dir = private.canonicalize()?.join("report-program");
    fs::create_dir(&dir)?;
    write(&dir.join("report.json"), &canonical)?;
    write(&dir.join("entry.c"), config.main_source(cobol)?)?;
    write(
        &dir.join("l400_prtf_program_v1.h"),
        include_str!("../../include/l400_prtf_program_v1.h"),
    )?;
    write(
        &dir.join("l400_prtf_records_v1.h"),
        include_str!("../../include/l400_prtf_records_v1.h"),
    )?;
    write(
        &dir.join("l400_format_v1.h"),
        include_str!("../../../format_bindings/include/l400_format_v1.h"),
    )?;
    for (name, format, prefix) in [
        ("header", plan.header.as_deref(), "hdr"),
        ("detail", Some(plan.detail.as_str()), "dtl"),
    ] {
        if let Some(format) = format {
            let record = &model.records()[format];
            write(
                &dir.join(format!("{name}.h")),
                record.c_header(prefix).map_err(invalid)?,
            )?;
            let copy = record
                .cobol_bindings(&prefix.to_ascii_uppercase())
                .map_err(invalid)?;
            for (suffix, content) in [
                ("record", copy.record),
                ("storage", copy.storage),
                ("procedures", copy.procedures),
            ] {
                write(&dir.join(format!("{prefix}_{suffix}.cpy")), content)?;
            }
        }
    }
    write(
        &dir.join("entry-declaration.h"),
        format!(
            r#"#include "l400_prtf_records_v1.h"
extern int {}(const l400_prtf_context_v1 *const *);
"#,
            config.entry
        ),
    )?;
    let input = dir.join(if cobol { "source.cob" } else { "source.c" });
    write(&input, original)?;
    let object = dir.join("producer.o");
    if cobol {
        run(
            Command::new(tool("COBC", "cobc")?)
                .args([
                    "-free",
                    "-Wall",
                    "-Wextra",
                    "-Werror",
                    "-fstatic-call",
                    "-c",
                    "-A",
                    "-fPIC",
                ])
                .arg("-I")
                .arg(&dir)
                .arg(&input)
                .arg("-o")
                .arg(&object),
            &dir,
            "producer",
        )?;
    } else {
        run(
            Command::new(tool("CC", "cc")?)
                .args([
                    "-std=c11",
                    "-Wall",
                    "-Wextra",
                    "-Werror",
                    "-pedantic",
                    "-fPIC",
                    "-c",
                ])
                .arg("-include")
                .arg(dir.join("entry-declaration.h"))
                .arg(&input)
                .arg("-I")
                .arg(&dir)
                .arg("-o")
                .arg(&object),
            &dir,
            "producer",
        )?;
    }
    super::read_native_module(&object)?;
    let symbols = run(
        Command::new(tool("NM", "nm")?)
            .args(["--format=posix", "--defined-only", "--extern-only"])
            .arg(&object),
        &dir,
        "symbols",
    )?;
    if !symbols.lines().any(|line| {
        let mut f = line.split_whitespace();
        f.next() == Some(&config.entry) && f.next() == Some("T")
    }) || symbols
        .lines()
        .any(|line| line.split_whitespace().next() == Some("main"))
    {
        return Err(invalid(
            "Producer must define exact configured entry and must not define main",
        ));
    }
    let output = dir.join("program");
    let mut cc = Command::new(tool("CC", "cc")?);
    cc.args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-pedantic"])
        .arg(dir.join("entry.c"))
        .arg(&object)
        .arg(runtime.canonicalize()?)
        .arg("-I")
        .arg(&dir);
    if cobol {
        if let Some(i) = std::env::var_os("L400_COBOL_INCLUDEDIR") {
            cc.arg("-I").arg(i);
        }
        if let Some(l) = std::env::var_os("L400_COBOL_LIBDIR") {
            cc.arg("-L").arg(l);
        }
        cc.arg("-lcob");
    }
    cc.args(["-ldl", "-lpthread", "-lm", "-o"]).arg(&output);
    run(&mut cc, &dir, "link-main")?;
    super::open_native_program_output(&output)?.sync_all()?;
    Ok(output)
}
