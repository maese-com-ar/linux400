//! Standalone COBSQL2 producer. Ordinary archive files, never catalog objects.
use l400_rpg_frontend::native_cobol::{Options, compile};
use std::{collections::BTreeMap, ffi::OsString, path::Path, process::ExitCode};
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
