//! Linked public-library consumer for the no-effect maintenance barrier.
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 3 || !["YES", "NO"].contains(&args[2].as_str()) {
        eprintln!("Usage: ptf_maintenance_guard_probe APPLY|ROLLBACK|CHECK ID YES|NO");
        return ExitCode::from(2);
    }
    let confirm = args[2] == "YES";
    let result = match args[0].as_str() {
        "APPLY" => l400::ptf::apply_ptf(&args[1], confirm),
        "ROLLBACK" => l400::ptf::rollback_ptf(&args[1], confirm),
        "CHECK" => l400::ptf::check_ptf(&args[1]),
        _ => return ExitCode::from(2),
    };
    match result {
        Ok(message) => {
            println!(
                "{}",
                serde_json::json!({"result":"SUCCESS", "message":message})
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            println!(
                "{}",
                serde_json::json!({"result":"REJECTED", "error":error})
            );
            ExitCode::from(1)
        }
    }
}
