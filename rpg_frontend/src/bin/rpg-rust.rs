use l400_rpg_frontend::{Program, io::IoProgram, sql::SqlProgram};
use std::io::{Read, Write};
fn main() -> std::process::ExitCode {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args == ["--help"] {
        println!(
            "Usage: rpg-rust [--sql] [--input] | --fixed | --service NAME[,NAME...] | --borrowed-service NAME[,NAME...] | --service-client < source.rpgle > program.rs\nCompile RPG-FREE1 to a Rust module using l400-rpg-frontend 0.1.0.\n--sql emits a native SQL body requiring precompiled metadata and an explicit dispatcher.\n--input emits a native record I/O body requiring precompiled metadata and an in-memory InputSession.\n--sql --input combines both; SQL transaction commands do not undo working records.\n--fixed compiles RPG-COLUMN1 standalone D, fixed C and column-limited free source, without SQL or DCL-F.\n--service emits selected native procedures with resident globals and staged value-result formals.\n--borrowed-service emits procedure-only DCL-PR imports sharing the caller budget/context.\n--service-client emits DCL-PR calls over an explicit borrowed local-service dispatcher.\nCompile/link that module with Cargo; no installation or execution is performed."
        );
        return std::process::ExitCode::SUCCESS;
    }
    let sql = args.iter().any(|a| a == "--sql");
    let input = args.iter().any(|a| a == "--input");
    let fixed = args.iter().any(|a| a == "--fixed");
    let service = args.len() == 2 && args[0] == "--service";
    let borrowed = args.len() == 2 && args[0] == "--borrowed-service";
    let client = args == ["--service-client"];
    if !service
        && !borrowed
        && !client
        && (args.len() != usize::from(sql) + usize::from(input) + usize::from(fixed)
            || (fixed && (sql || input)))
    {
        eprintln!(
            "Usage: rpg-rust [--sql] [--input] | --fixed | --service NAME[,NAME...] | --borrowed-service NAME[,NAME...] | --service-client < source.rpgle > program.rs"
        );
        return std::process::ExitCode::from(2);
    }
    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        let mut source = String::new();
        std::io::stdin()
            .lock()
            .take(65537)
            .read_to_string(&mut source)?;
        let module = if client {
            l400_rpg_frontend::service_client::ClientProgram::compile(&source)?
                .emit_rust_module()?
        } else if borrowed {
            l400_rpg_frontend::service_producer::BorrowedProgram::compile(&source)?
                .emit_rust_module(&args[1].split(',').collect::<Vec<_>>())?
        } else if service {
            Program::compile(&source)?
                .emit_service_module(&args[1].split(',').collect::<Vec<_>>())?
        } else if fixed {
            Program::compile_fixed(&source)?.emit_rust_module()?
        } else if sql && input {
            SqlProgram::precompile_with_records(&source)?.emit_rust_module()?
        } else if sql {
            SqlProgram::precompile(&source)?.emit_rust_module()?
        } else if input {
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
