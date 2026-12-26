use l400_rpg_frontend::{
    ExecutionLimits, Program,
    debug::{self, Breakpoint, Command, Options, Status, Stop},
};
use std::{
    collections::BTreeMap,
    io::{BufRead, Read, Write},
};
const HELP: &str = "Usage: rpg-debug --source PATH [--fixed] [--break LINE[:COLUMN] ...] [--input NAME=VALUE ...] [--steps 1..100000] [--depth 1..32]\nPure RPG interpreter; no native/installed/SQL/file-I/O debugging or signals.\nAt a stop: step | next | out | continue | print NAME | global NAME | locals | globals | where | quit | help\nBreakpoints target executable statements/loop tests. Commands read stdin; EOF stops execution. Inspection never evaluates expressions or changes variables.";
fn point(raw: &str) -> Result<Breakpoint, Box<dyn std::error::Error>> {
    let (line, column) = raw
        .split_once(':')
        .map_or((raw, None), |(a, b)| (a, Some(b)));
    let line = line.parse::<usize>()?;
    let column = column.map(str::parse::<usize>).transpose()?;
    if line == 0 || column == Some(0) {
        return Err("Breakpoint coordinates start at1".into());
    }
    Ok(Breakpoint { line, column })
}
fn show(name: &str, v: &debug::Variable) -> String {
    format!(
        "{name} {} = {:?}{}{}",
        v.kind,
        v.text,
        if v.local { " LOCAL" } else { " GLOBAL" },
        if v.readonly { " CONST" } else { "" }
    )
}
fn prompt(
    snapshot: &Stop,
    reader: &mut impl BufRead,
    output: &mut impl Write,
) -> std::io::Result<Command> {
    writeln!(
        output,
        "STOP {:?} {}:{} {} {:?}",
        snapshot.reason,
        snapshot.site.location.line,
        snapshot.site.location.column,
        snapshot.site.procedure.as_deref().unwrap_or("MAIN"),
        snapshot.site.kind
    )?;
    loop {
        output.flush()?;
        let mut bytes = vec![];
        reader.take(257).read_until(b'\n', &mut bytes)?;
        if bytes.is_empty() {
            writeln!(
                output,
                "Input ended; interpreter stopped before current operation"
            )?;
            return Ok(Command::Stop);
        }
        if bytes.len() > 256 {
            return Err(std::io::Error::other("Debugger command exceeds256 bytes"));
        }
        let line = std::str::from_utf8(&bytes)
            .map_err(|_| std::io::Error::other("Debugger commands require UTF-8"))?;
        let words = line.split_whitespace().collect::<Vec<_>>();
        match words.as_slice() {
            ["continue"] => return Ok(Command::Continue),
            ["step"] => return Ok(Command::StepInto),
            ["next"] => return Ok(Command::StepOver),
            ["out"] => return Ok(Command::StepOut),
            ["quit"] => return Ok(Command::Stop),
            ["where"] => {
                for f in &snapshot.stack {
                    writeln!(
                        output,
                        "FRAME {} {:?}",
                        f.procedure.as_deref().unwrap_or("MAIN"),
                        f.call_site
                    )?;
                }
            }
            ["locals"] | ["globals"] => {
                let vars = if words[0] == "globals" {
                    &snapshot.globals
                } else {
                    &snapshot.variables
                };
                for (n, v) in vars {
                    if words[0] == "globals" || v.local {
                        writeln!(output, "{}", show(n, v))?;
                    }
                }
            }
            [command, name] if matches!(*command, "print" | "global") => {
                let vars = if *command == "global" {
                    &snapshot.globals
                } else {
                    &snapshot.variables
                };
                let name = name.to_ascii_uppercase();
                if let Some(v) = vars.get(&name) {
                    writeln!(output, "{}", show(&name, v))?;
                    if !v.aliases.is_empty() {
                        writeln!(output, "ALIASES {}", v.aliases.join(","))?;
                    }
                } else {
                    writeln!(output, "Unknown variable: {name}")?;
                }
            }
            ["help"] => writeln!(
                output,
                "step/next/out/continue; print NAME/global NAME; locals/globals/where; quit. No assignments or expression evaluation."
            )?,
            _ => writeln!(
                output,
                "Unknown command; use help. Execution remains paused."
            )?,
        }
    }
}
fn run() -> Result<u8, Box<dyn std::error::Error>> {
    let args = std::env::args_os()
        .skip(1)
        .map(|x| x.into_string())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| "Arguments must be UTF-8")?;
    if args == ["--help"] {
        println!("{HELP}");
        return Ok(0);
    }
    let (mut source, mut fixed, mut options, mut inputs) =
        (None, false, Options::default(), BTreeMap::new());
    let mut seen = std::collections::BTreeSet::new();
    let mut i = 0;
    while i < args.len() {
        let key = args[i].as_str();
        if key == "--fixed" {
            if fixed {
                return Err(HELP.into());
            }
            fixed = true;
            i += 1;
            continue;
        }
        let value = args.get(i + 1).ok_or(HELP)?;
        match key {
            "--source" => {
                if source.replace(value.clone()).is_some() {
                    return Err(HELP.into());
                }
            }
            "--break" => options.breakpoints.push(point(value)?),
            "--input" => {
                let (n, v) = value.split_once('=').ok_or("Expected NAME=VALUE")?;
                if inputs.insert(n.to_string(), v.to_string()).is_some() {
                    return Err("Duplicate input".into());
                }
            }
            "--steps" | "--depth" => {
                if !seen.insert(key) {
                    return Err(HELP.into());
                }
                if key == "--steps" {
                    options.limits.steps = value.parse()?;
                } else {
                    options.limits.call_depth = value.parse()?;
                }
            }
            _ => return Err(HELP.into()),
        }
        i += 2;
    }
    let ExecutionLimits { steps, call_depth } = options.limits;
    if !(1..=100000).contains(&steps) || !(1..=32).contains(&call_depth) {
        return Err("Invalid interpreter limits".into());
    }
    let mut text = String::new();
    std::fs::File::open(source.ok_or(HELP)?)?
        .take(65537)
        .read_to_string(&mut text)?;
    let p = if fixed {
        Program::compile_fixed(&text)?
    } else {
        Program::compile(&text)?
    };
    let mut reader = std::io::stdin().lock();
    let mut output = std::io::stdout().lock();
    let mut io_error = None;
    let report = p.debug(&inputs, &options, |snapshot| {
        match prompt(snapshot, &mut reader, &mut output) {
            Ok(c) => c,
            Err(e) => {
                io_error = Some(e);
                Command::Stop
            }
        }
    })?;
    if let Some(e) = io_error {
        return Err(e.into());
    }
    writeln!(output, "RESULT {:?}", report.status)?;
    for name in p.variables() {
        writeln!(output, "{name} = {:?}", report.globals.text(&name)?)?;
    }
    Ok(match report.status {
        Status::Completed => 0,
        Status::Stopped => 3,
        Status::Failed(_) => 1,
    })
}
fn main() -> std::process::ExitCode {
    match run() {
        Ok(code) => std::process::ExitCode::from(code),
        Err(e) => {
            eprintln!("rpg-debug: {e}");
            std::process::ExitCode::from(2)
        }
    }
}
