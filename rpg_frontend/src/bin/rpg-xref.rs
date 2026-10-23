use l400_rpg_frontend::{Program, xref::SymbolId};
use std::io::{Read, Write};
const HELP: &str = "Usage: rpg-xref --source PATH [--fixed | --profile pure|sql|io|sql-io] [--symbol *GLOBAL/NAME|PROCEDURE/NAME]\nRPG-XREF1 direct typed-AST definitions/reads/writes/calls/argument aliases; no execution.\nPure RPG-FREE1 or explicit RPG-COLUMN1, source <=65536 bytes. Exact lexical symbol filter.\nExplicit sql/io/sql-io profiles add typed SQL hosts/NULL/cursor and DCL-F/record/status source occurrences.\nIncludes unreachable branches/procedures; no execution, transitive alias/dataflow or installed SQL/PF/LF/object dependencies. Cursor parameters are binding sites, not reads at DECLARE.";
fn run() -> Result<String, Box<dyn std::error::Error>> {
    let args = std::env::args_os()
        .skip(1)
        .map(|s| s.into_string())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| "Arguments must be UTF-8")?;
    if args == ["--help"] {
        return Ok(format!("{HELP}\n"));
    }
    let (mut source, mut fixed, mut filter) = (None, false, None);
    let mut profile = None;
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--fixed" {
            if fixed {
                return Err(HELP.into());
            }
            fixed = true;
            i += 1;
            continue;
        }
        let value = args.get(i + 1).ok_or(HELP)?;
        match args[i].as_str() {
            "--source" => {
                if source.replace(value.clone()).is_some() {
                    return Err(HELP.into());
                }
            }
            "--profile" => {
                if profile.replace(value.clone()).is_some()
                    || !["pure", "sql", "io", "sql-io"].contains(&value.as_str())
                {
                    return Err(HELP.into());
                }
            }
            "--symbol" => {
                if filter.is_some() {
                    return Err(HELP.into());
                }
                let (scope, name) = value
                    .split_once('/')
                    .ok_or("Expected *GLOBAL/NAME or PROCEDURE/NAME")?;
                if name.is_empty() || scope.is_empty() {
                    return Err(HELP.into());
                }
                filter = Some(SymbolId {
                    procedure: if scope.eq_ignore_ascii_case("*GLOBAL") {
                        None
                    } else {
                        Some(scope.to_ascii_uppercase())
                    },
                    name: name.to_ascii_uppercase(),
                });
            }
            _ => return Err(HELP.into()),
        }
        i += 2;
    }
    if fixed && profile.is_some() {
        return Err("--fixed and --profile are mutually exclusive".into());
    }
    let mut text = String::new();
    std::fs::File::open(source.ok_or(HELP)?)?
        .take(65537)
        .read_to_string(&mut text)?;
    let index = if fixed {
        Program::compile_fixed(&text)?.cross_reference()?
    } else {
        match profile.as_deref().unwrap_or("pure") {
            "pure" => Program::compile(&text)?.cross_reference()?,
            "sql" => l400_rpg_frontend::sql::SqlProgram::precompile(&text)?.cross_reference()?,
            "io" => l400_rpg_frontend::io::IoProgram::compile(&text)?.cross_reference()?,
            "sql-io" => l400_rpg_frontend::sql::SqlProgram::precompile_with_records(&text)?
                .cross_reference()?,
            _ => unreachable!("validated profile"),
        }
    };
    Ok(index.listing(filter.as_ref())?)
}
fn main() -> std::process::ExitCode {
    match run() {
        Ok(text) => match std::io::stdout().lock().write_all(text.as_bytes()) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("rpg-xref: {e}");
                std::process::ExitCode::from(2)
            }
        },
        Err(e) => {
            eprintln!("rpg-xref: {e}");
            std::process::ExitCode::from(2)
        }
    }
}
