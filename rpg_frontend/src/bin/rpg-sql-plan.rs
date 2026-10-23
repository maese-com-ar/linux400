use l400_rpg_frontend::sql::SqlProgram;
use std::io::{Read, Write};
fn main() -> std::process::ExitCode {
    let result = (|| -> Result<String, Box<dyn std::error::Error>> {
        let args = std::env::args_os().skip(1).collect::<Vec<_>>();
        if args == ["--help"] {
            return Ok("Usage: rpg-sql-plan < source.rpgle\nPrecompile host/NULL bindings only; no SQL/RPG execution, cursor or transaction.\n".into());
        }
        if !args.is_empty() {
            return Err("Usage: rpg-sql-plan < source.rpgle".into());
        }
        let mut source = String::new();
        std::io::stdin()
            .lock()
            .take(65537)
            .read_to_string(&mut source)?;
        let program = SqlProgram::precompile(&source)?;
        let mut out = String::from(
            "PRECOMPILE ONLY: SQL syntax/objects/types require the real backend; execution is not connected.\n",
        );
        for (i, plan) in program.statements().iter().enumerate() {
            out.push_str(&format!(
                "Statement {} {:?} at {}:{}; {} parameters, {} targets\n{}\n",
                i + 1,
                plan.mode(),
                plan.line(),
                plan.column(),
                plan.parameters().len(),
                plan.targets().len(),
                plan.query()
            ));
        }
        Ok(out)
    })();
    match result {
        Ok(out) => match std::io::stdout().lock().write_all(out.as_bytes()) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("rpg-sql-plan: {e}");
                std::process::ExitCode::from(2)
            }
        },
        Err(e) => {
            eprintln!("rpg-sql-plan: {e}");
            std::process::ExitCode::from(2)
        }
    }
}
