use l400_source_tools::{
    build::{self, Content, Receipt, Role, SourceGroup},
    multifile::References,
};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
};
const HELP: &str = "Usage: build-references capture --name LABEL --tool LABEL --input source|dependency ID PATH --output generated|artifact|observation ID PATH [--alias SOURCE_ID OBSERVED_PATH] [--source UNIT AUX_ID CI_ID]\n       build-references verify|list|locate --receipt PATH --file ID PATH [--file ...] [--row ZERO_BASED]\nCapture a thin local byte association; hashes are not compiler provenance or installed authority. Supply every current input/output explicitly. No paths in receipts/observations are opened. locate returns a logical file id and byte position, never executes an artifact.";
fn read(
    path: &Path,
    limit: usize,
    total: &mut usize,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut out = vec![];
    std::fs::File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut out)?;
    *total = total
        .checked_add(out.len())
        .filter(|n| *n <= build::MAX_TOTAL)
        .ok_or("Build byte budget exceeded")?;
    if out.len() > limit {
        return Err("File byte budget exceeded".into());
    }
    Ok(out)
}
fn run() -> Result<String, Box<dyn std::error::Error>> {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    if args == ["--help"] {
        return Ok(format!("{HELP}\n"));
    }
    let command = args.first().and_then(|s| s.to_str()).ok_or(HELP)?;
    if !["capture", "verify", "list", "locate"].contains(&command) {
        return Err(HELP.into());
    }
    let capture = command == "capture";
    let mut name = None;
    let mut tool = None;
    let mut receipt_path = None;
    let mut row = None;
    let mut paths = vec![];
    let mut aliases = vec![];
    let mut groups = vec![];
    let mut i = 1;
    let text = |n: usize| args.get(n).and_then(|s| s.to_str()).ok_or(HELP);
    while i < args.len() {
        match text(i)? {
            "--name" if capture => {
                if name.replace(text(i + 1)?.to_string()).is_some() {
                    return Err(HELP.into());
                }
                i += 2;
            }
            "--tool" if capture => {
                if tool.replace(text(i + 1)?.to_string()).is_some() {
                    return Err(HELP.into());
                }
                i += 2;
            }
            flag @ ("--input" | "--output") if capture => {
                let role = Role::parse(&text(i + 1)?.to_ascii_uppercase())?;
                let input = matches!(role, Role::Source | Role::Dependency);
                if (flag == "--input") != input {
                    return Err("File role/direction mismatch".into());
                }
                paths.push((
                    text(i + 2)?.to_string(),
                    Some(role),
                    PathBuf::from(args.get(i + 3).ok_or(HELP)?),
                ));
                i += 4;
            }
            "--alias" if capture => {
                aliases.push((text(i + 2)?.into(), text(i + 1)?.into()));
                i += 3;
            }
            "--source" if capture => {
                groups.push(SourceGroup {
                    unit: text(i + 1)?.into(),
                    aux: text(i + 2)?.into(),
                    graph: text(i + 3)?.into(),
                });
                i += 4;
            }
            "--receipt" if !capture => {
                if receipt_path
                    .replace(PathBuf::from(args.get(i + 1).ok_or(HELP)?))
                    .is_some()
                {
                    return Err(HELP.into());
                }
                i += 2;
            }
            "--file" if !capture => {
                paths.push((
                    text(i + 1)?.to_string(),
                    None,
                    PathBuf::from(args.get(i + 2).ok_or(HELP)?),
                ));
                i += 3;
            }
            "--row" if command == "locate" => {
                if row.replace(text(i + 1)?.parse::<usize>()?).is_some() {
                    return Err(HELP.into());
                }
                i += 2;
            }
            _ => return Err(HELP.into()),
        }
        if paths.len() > build::MAX_FILES || aliases.len() > 256 || groups.len() > 32 {
            return Err("Argument count budget exceeded".into());
        }
    }
    let mut total = 0;
    let old = if capture {
        None
    } else {
        let bytes = read(&receipt_path.ok_or(HELP)?, 65536, &mut 0)?;
        Some(Receipt::from_manifest(std::str::from_utf8(&bytes)?)?)
    };
    let mut owned = vec![];
    for (id, role, path) in paths {
        let role = match role {
            Some(r) => r,
            None => {
                old.as_ref()
                    .unwrap()
                    .files()
                    .get(&id)
                    .ok_or("Unexpected current file id")?
                    .role
            }
        };
        let bytes = read(&path, role.limit(), &mut total)?;
        owned.push((id, role, bytes));
    }
    let files = owned
        .iter()
        .map(|(id, role, bytes)| Content {
            id,
            role: *role,
            bytes,
        })
        .collect::<Vec<_>>();
    if capture {
        return Ok(Receipt::capture(
            &name.ok_or(HELP)?,
            &tool.ok_or(HELP)?,
            &files,
            &aliases,
            &groups,
        )?
        .manifest());
    }
    let receipt = old.unwrap();
    let verified = receipt.verify(&files)?;
    if command == "verify" {
        return Ok(format!(
            "PASS {} {} files={}\n",
            receipt.name(),
            receipt.revision().hex(),
            receipt.files().len()
        ));
    }
    let mut view = References::new(&verified)?;
    if command == "list" {
        use std::fmt::Write;
        let mut out = format!(
            "L400-BUILD-REFERENCES1 {} {}\n",
            receipt.name(),
            receipt.revision().hex()
        );
        for (i, e) in view.entries().enumerate() {
            writeln!(
                out,
                "ROW\t{i}\t{}\t{:?}\t{}\t{}\t{}\t{}\t{:?}",
                e.unit, e.kind, e.symbol, e.alias, e.line, e.column, e.availability
            )?;
            if out.len() > 8 * 1024 * 1024 {
                return Err("Reference report exceeds8MiB".into());
            }
        }
        return Ok(out);
    }
    view.select(row.ok_or(HELP)?)?;
    let target = view.locate(&files)?;
    Ok(format!(
        "LOCATE\t{}\t{}\t{}\t{}\t{}\t{}\n",
        target.file,
        target.build.hex(),
        target.revision.hex(),
        target.row + 1,
        target.column + 1,
        target.byte_offset
    ))
}
fn main() -> std::process::ExitCode {
    match run() {
        Ok(text) => match std::io::stdout().lock().write_all(text.as_bytes()) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("build-references: {e}");
                std::process::ExitCode::from(2)
            }
        },
        Err(e) => {
            eprintln!("build-references: {e}");
            std::process::ExitCode::from(2)
        }
    }
}
