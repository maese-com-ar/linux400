use l400_source_tools::native_refs::{
    Index, Language, MAX_OBSERVATION, MAX_REPORT, MAX_UNITS, Unit,
};
use l400_source_tools::source_refs;
use std::{
    io::{Read, Write},
    path::Path,
};
const HELP: &str = "Usage: native-xref --unit LABEL c|cl|cobol|rpg READELF_TEXT [--unit ...] [--symbol EXACT_NAME] [--root LABEL] [--source LABEL GCC_AUX GCC_CI]\nGenerate observations explicitly with: LC_ALL=C readelf -h -s -W --sym-base=16 --no-demangle unit.o\nReads supplied ASCII observations only; does not open inferred object paths, execute tools/artifacts, resolve installed objects or certify ABI/authority/link success. Limits32units,2MiB each/8MiB aggregate/65536symbols. Language is caller-declared. Optional --source joins GCC -aux-info/-fcallgraph-info observations; prototypes remain compiler text, not ABI validation. Weak/common/IFUNC need linker decisions; unresolved frontier stays visible.";
fn run() -> Result<String, Box<dyn std::error::Error>> {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    if args == ["--help"] {
        return Ok(format!("{HELP}\n"));
    }
    let mut units = vec![];
    let mut sources = vec![];
    let mut filter = None;
    let mut root = None;
    let mut total = 0;
    let mut i = 0;
    while i < args.len() {
        match args[i].to_str().ok_or(HELP)? {
            "--unit" => {
                if units.len() == MAX_UNITS {
                    return Err("At most 32 units".into());
                }
                let label = args.get(i + 1).and_then(|s| s.to_str()).ok_or(HELP)?;
                let language =
                    Language::parse(args.get(i + 2).and_then(|s| s.to_str()).ok_or(HELP)?)?;
                let path = Path::new(args.get(i + 3).ok_or(HELP)?);
                let mut bytes = vec![];
                std::fs::File::open(path)?
                    .take(MAX_OBSERVATION as u64 + 1)
                    .read_to_end(&mut bytes)?;
                total += bytes.len();
                if bytes.len() > MAX_OBSERVATION || total > 8 * 1024 * 1024 {
                    return Err("Observation byte budget exceeded".into());
                }
                units.push(Unit::from_readelf(
                    label,
                    language,
                    std::str::from_utf8(&bytes)?,
                )?);
                i += 4;
            }
            "--source" => {
                if sources.len() == MAX_UNITS {
                    return Err("At most32source units".into());
                }
                let label = args.get(i + 1).and_then(|s| s.to_str()).ok_or(HELP)?;
                let mut observations = vec![];
                for offset in [2, 3] {
                    let path = Path::new(args.get(i + offset).ok_or(HELP)?);
                    let mut bytes = vec![];
                    std::fs::File::open(path)?
                        .take(MAX_OBSERVATION as u64 + 1)
                        .read_to_end(&mut bytes)?;
                    total += bytes.len();
                    if bytes.len() > MAX_OBSERVATION || total > 8 * 1024 * 1024 {
                        return Err("Observation byte budget exceeded".into());
                    }
                    observations.push(String::from_utf8(bytes)?);
                }
                sources.push(source_refs::Unit::from_gcc(
                    label,
                    &observations[0],
                    &observations[1],
                )?);
                i += 4;
            }
            "--symbol" => {
                if filter.is_some() {
                    return Err(HELP.into());
                }
                filter = Some(
                    args.get(i + 1)
                        .and_then(|s| s.to_str())
                        .ok_or(HELP)?
                        .to_string(),
                );
                i += 2;
            }
            "--root" => {
                if root.is_some() {
                    return Err(HELP.into());
                }
                root = Some(
                    args.get(i + 1)
                        .and_then(|s| s.to_str())
                        .ok_or(HELP)?
                        .to_string(),
                );
                i += 2;
            }
            _ => return Err(HELP.into()),
        }
    }
    let index = Index::new(units)?;
    let mut out = index.listing(filter.as_deref())?;
    if let Some(root) = root {
        let reachable = index.reachable_candidates(&root)?;
        out.push_str(&format!(
            "REACHABLE\t{}\t{}\n",
            root,
            reachable.units.join(",")
        ));
        for r in reachable.frontier {
            out.push_str(&format!(
                "FRONTIER\t{}\t{}\t{:?}\n",
                r.from, r.name, r.resolution
            ));
            if out.len() > MAX_REPORT {
                return Err("Reference report exceeds 8MiB".into());
            }
        }
    }
    if out.len() > MAX_REPORT {
        return Err("Reference report exceeds 8MiB".into());
    }
    source_refs::append_listing(&index, &sources, filter.as_deref(), &mut out)?;
    Ok(out)
}
fn main() -> std::process::ExitCode {
    match run() {
        Ok(text) => match std::io::stdout().lock().write_all(text.as_bytes()) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("native-xref: {e}");
                std::process::ExitCode::from(2)
            }
        },
        Err(e) => {
            eprintln!("native-xref: {e}");
            std::process::ExitCode::from(2)
        }
    }
}
