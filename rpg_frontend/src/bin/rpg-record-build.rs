use l400_format_file::{Catalog, CompiledFile, FileName, MAX_FILES, MAX_MANIFEST_BYTES};
use l400_rpg_frontend::record_build::{Binding, RecordBuild};
use std::{
    collections::BTreeMap,
    io::{Read, Write},
    path::Path,
};
const HELP: &str = "Usage:\n  rpg-record-build capture --program LIB/PGM --source PATH --input DS=LIB/FILE/FORMAT --output DS=LIB/FILE/FORMAT --file DDS_MANIFEST [--file ...]\n  rpg-record-build check --manifest BUILD_MANIFEST --file DDS_MANIFEST [--file ...]\n  rpg-record-build emit --manifest BUILD_MANIFEST --prefix name --part header|rust --file DDS_MANIFEST [--file ...]\nOutputs only after complete source/record validation; no installed object, program execution or implicit dependency paths. Source/manifest limits64/256KiB, aggregate DDS manifests8MiB, at most256files. Native header/module require same toolchain/target; no object authority or signature.";
fn read(path: &str, maximum: usize) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut bytes = vec![];
    std::fs::File::open(Path::new(path))?
        .take(maximum as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > maximum {
        return Err("Input exceeds byte limit".into());
    }
    Ok(bytes)
}
fn run() -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let args = std::env::args_os()
        .skip(1)
        .map(|s| s.into_string())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| "Arguments must be UTF-8 text")?;
    if args == ["--help"] {
        return Ok(format!("{HELP}\n").into_bytes());
    }
    let mode = args.first().ok_or(HELP)?;
    let allowed: &[&str] = match mode.as_str() {
        "capture" => &["--program", "--source", "--input", "--output"],
        "check" => &["--manifest"],
        "emit" => &["--manifest", "--prefix", "--part"],
        _ => return Err(HELP.into()),
    };
    let mut options = BTreeMap::new();
    let mut files = vec![];
    if !(args.len() - 1).is_multiple_of(2) {
        return Err(HELP.into());
    }
    for pair in args[1..].chunks(2) {
        let key = pair[0].as_str();
        if key == "--file" {
            files.push(pair[1].as_str());
        } else if !allowed.contains(&key) || options.insert(key, pair[1].as_str()).is_some() {
            return Err(HELP.into());
        }
    }
    if options.len() != allowed.len() || files.is_empty() || files.len() > MAX_FILES {
        return Err(HELP.into());
    }
    if mode == "emit" && !matches!(options["--part"], "header" | "rust") {
        return Err(HELP.into());
    }
    let mut total = 0usize;
    let mut candidate = vec![];
    for path in files {
        let bytes = read(path, MAX_MANIFEST_BYTES)?;
        total += bytes.len();
        if total > 8 * 1024 * 1024 {
            return Err("Aggregate DDS manifests exceed8MiB".into());
        }
        candidate.push(CompiledFile::from_manifest(&bytes)?);
    }
    let catalog = Catalog::new(candidate)?;
    let build = if mode == "capture" {
        let (library, program) = options["--program"]
            .split_once('/')
            .ok_or("Expected LIB/PGM")?;
        let name = FileName::new(library, program)?;
        let source = String::from_utf8(read(options["--source"], 65536)?)?;
        let binding = |text: &str| -> Result<Binding, Box<dyn std::error::Error>> {
            let (structure, target) = text.split_once('=').ok_or("Expected DS=LIB/FILE/FORMAT")?;
            let parts = target.split('/').collect::<Vec<_>>();
            if parts.len() != 3 {
                return Err("Expected DS=LIB/FILE/FORMAT".into());
            }
            let key = FileName::new(parts[0], parts[1])?;
            let file = catalog
                .files()
                .get(&key)
                .ok_or("Referenced *FILE is absent from candidate manifests")?;
            Ok(Binding {
                structure: structure.into(),
                reference: file.reference(parts[2])?,
            })
        };
        RecordBuild::compile(
            name,
            &source,
            binding(options["--input"])?,
            binding(options["--output"])?,
            &catalog,
        )?
    } else {
        RecordBuild::from_manifest(&read(options["--manifest"], MAX_MANIFEST_BYTES)?, &catalog)?
    };
    Ok(match mode.as_str() {
        "capture" => build.manifest(),
        "emit" => if options["--part"] == "header" {
            build.header(options["--prefix"])?
        } else {
            build.rust_module(options["--prefix"])?
        }
        .into_bytes(),
        _ => format!(
            "PASS {} RPG-FREE1-RECORDS1\nINPUT {} {}/{}\nOUTPUT {} {}/{}\n",
            build.name(),
            build.input().structure,
            build.input().reference.file(),
            build.input().reference.format(),
            build.output().structure,
            build.output().reference.file(),
            build.output().reference.format()
        )
        .into_bytes(),
    })
}
fn main() -> std::process::ExitCode {
    match run() {
        Ok(bytes) => match std::io::stdout().lock().write_all(&bytes) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("rpg-record-build: {e}");
                std::process::ExitCode::from(2)
            }
        },
        Err(e) => {
            eprintln!("rpg-record-build: {e}");
            std::process::ExitCode::from(2)
        }
    }
}
