use l400_rpg_frontend::Program;
use std::io::Read;
fn main() -> std::process::ExitCode {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args == ["--help"] {
        println!(
            "Usage: rpg-check < source.rpgle\nCheck the RPG-FREE1 source and typed AST; no native output or program execution."
        );
        return std::process::ExitCode::SUCCESS;
    }
    if !args.is_empty() {
        eprintln!("Usage: rpg-check < source.rpgle");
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
    match Program::compile(&source) {
        Ok(program) => {
            println!(
                "PASS RPG-FREE1 typed AST: {} variables/subfields; no native output or execution",
                program.variables().len()
            );
            std::process::ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            std::process::ExitCode::from(2)
        }
    }
}
