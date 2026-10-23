use l400_rpg_frontend::{Program, io::IoProgram, sql::SqlProgram};
use std::io::{Read, Write};
fn main() -> std::process::ExitCode {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args == ["--help"] {
        println!(
            "Usage: rpg-rust [--sql | --input] < source.rpgle > program.rs\nCompile RPG-FREE1 to a Rust module using l400-rpg-frontend 0.1.0.\n--sql emits a native SQL body requiring precompiled metadata and an explicit dispatcher.\n--input emits a native record I/O body requiring precompiled metadata and an in-memory InputSession.\nCompile/link that module with Cargo; no installation or execution is performed."
        );
        return std::process::ExitCode::SUCCESS;
    }
    if !args.is_empty() && args != ["--sql"] && args != ["--input"] {
        eprintln!("Usage: rpg-rust [--sql | --input] < source.rpgle > program.rs");
        return std::process::ExitCode::from(2);
    }
    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        let mut source = String::new();
        std::io::stdin()
            .lock()
            .take(65537)
            .read_to_string(&mut source)?;
        let module = if args == ["--sql"] {
            SqlProgram::precompile(&source)?.emit_rust_module()?
        } else if args == ["--input"] {
            IoProgram::compile(&source)?.emit_rust_module()?
        } else {
            Program::compile(&source)?.emit_rust_module()?
        };
        std::io::stdout().lock().write_all(module.as_bytes())?;
        Ok(())
    })();
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("rpg-rust: {e}");
            std::process::ExitCode::from(2)
        }
    }
}
