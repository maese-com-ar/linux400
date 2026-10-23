use l400_rpg_frontend::Program;
use std::io::{Read, Write};
const USAGE: &str = "Usage: rpg-c-bindgen --prefix name --part header|rust < source.rpgle\nGenerate a C11 argument header or native Rust module with a C export.\nNo installation, program execution or SQL precompilation.";
fn main() -> std::process::ExitCode {
    let args = std::env::args_os()
        .skip(1)
        .map(|x| x.into_string())
        .collect::<Result<Vec<_>, _>>();
    let result = (|| -> Result<String, Box<dyn std::error::Error>> {
        let args = args.map_err(|_| "Arguments must be text")?;
        if args == ["--help"] {
            return Ok(format!("{USAGE}\n"));
        }
        if args.len() != 4
            || args[0] != "--prefix"
            || args[2] != "--part"
            || !matches!(args[3].as_str(), "header" | "rust")
        {
            return Err(USAGE.into());
        }
        let mut source = String::new();
        std::io::stdin()
            .lock()
            .take(65537)
            .read_to_string(&mut source)?;
        let program = Program::compile(&source)?;
        Ok(if args[3] == "header" {
            program.c_header(&args[1])?
        } else {
            program.emit_c_module(&args[1])?
        })
    })();
    match result {
        Ok(text) => match std::io::stdout().lock().write_all(text.as_bytes()) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("rpg-c-bindgen: {e}");
                std::process::ExitCode::from(2)
            }
        },
        Err(e) => {
            eprintln!("rpg-c-bindgen: {e}");
            std::process::ExitCode::from(2)
        }
    }
}
