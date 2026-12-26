use l400_rpg_frontend::{Program, io::IoProgram};
use std::io::Read;
fn main() -> std::process::ExitCode {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args == ["--help"] {
        println!(
            "Usage: rpg-check [--input | --fixed] < source.rpgle\n--input checks the explicit DCL-F record I/O profile (layout binding is separate).\n--fixed checks RPG-COLUMN1 standalone D, fixed C and column-limited free source.\nCheck the RPG-FREE1 source and typed AST; no native output or program execution."
        );
        return std::process::ExitCode::SUCCESS;
    }
    if !args.is_empty() && args != ["--input"] && args != ["--fixed"] {
        eprintln!("Usage: rpg-check [--input | --fixed] < source.rpgle");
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
    } else if args == ["--fixed"] {
        Program::compile_fixed(&source).map(|p| p.variables().len())
    } else {
        Program::compile(&source).map(|p| p.variables().len())
    };
    match result {
        Ok(program) => {
            println!(
                "PASS {} typed AST: {} variables/subfields; no native output or execution",
                if args == ["--fixed"] {
                    "RPG-COLUMN1"
                } else {
                    "RPG-FREE1"
                },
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
