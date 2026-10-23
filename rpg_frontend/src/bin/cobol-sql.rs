use l400_rpg_frontend::cobol_sql::CobolSqlProgram;
use std::io::{Read, Write};
fn main() -> std::process::ExitCode {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let help = "Usage: cobol-sql --prefix NAME --part cobol|c < source.cob\nPrecompile explicit COBSQL2 free source; no database/connection/program execution.\nSELECT INTO/DML, forward-only WITHOUT HOLD cursors, explicit BEGIN/COMMIT/ROLLBACK; scalar X, signed COMP-3 and S9(4) COMP-5 hosts, explicit SQLSTATE.\nSCROLL/HOLD, SQLCA/WHENEVER/arrays/qualified hosts/COPY are unsupported.";
    if args == ["--help"] {
        println!("{help}");
        return std::process::ExitCode::SUCCESS;
    }
    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        if args.len() != 4
            || args[0] != "--prefix"
            || args[2] != "--part"
            || !matches!(args[3].as_str(), "cobol" | "c")
        {
            return Err(help.into());
        }
        let mut source = String::new();
        std::io::stdin()
            .lock()
            .take(65537)
            .read_to_string(&mut source)?;
        let p = CobolSqlProgram::precompile(&source, &args[1])
            .map_err(|e| format!("COBOL line {}, column {}: {}", e.line, e.column, e.message))?;
        let out = if args[3] == "c" {
            p.c_source()
        } else {
            p.generated_source().into()
        };
        std::io::stdout().lock().write_all(out.as_bytes())?;
        Ok(())
    })();
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("cobol-sql: {e}");
            std::process::ExitCode::from(2)
        }
    }
}
