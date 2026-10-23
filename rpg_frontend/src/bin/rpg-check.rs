use l400_rpg_frontend::{Program, io::IoProgram};
use std::io::Read;
fn main() -> std::process::ExitCode {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args == ["--help"] {
        println!(
            "Usage: rpg-check [--input] < source.rpgle\n--input checks the explicit DCL-F record I/O profile (layout binding is separate).\nCheck the RPG-FREE1 source and typed AST; no native output or program execution."
        );
        return std::process::ExitCode::SUCCESS;
    }
    if !args.is_empty() && args != ["--input"] {
        eprintln!("Usage: rpg-check [--input] < source.rpgle");
        return std::process::ExitCode::from(2);
    }
    let mut source = String::new();
    if let Err(e) = std::io::stdin()
        .lock()
        .take(65537)
        .read_to_string(&mut source)
    {
        eprintln!("rpg-check: cannot read bounded source: {e}");
        return std::process::ExitCode::from(2);
    }
    let result = if args == ["--input"] {
        IoProgram::compile(&source).map(|p| p.variables().len())
    } else {
        Program::compile(&source).map(|p| p.variables().len())
    };
    match result {
        Ok(program) => {
            println!(
                "PASS RPG-FREE1 typed AST: {} variables/subfields; no native output or execution",
                program
            );
            std::process::ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            std::process::ExitCode::from(2)
        }
    }
}
