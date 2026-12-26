mod package;
use l400_ptf_create::{options, verify};

use std::process::ExitCode;

fn main() -> ExitCode {
    let args = std::env::args_os()
        .skip(1)
        .map(|v| v.into_string())
        .collect::<Result<Vec<_>, _>>();
    let Ok(args) = args else {
        eprintln!("PTF arguments require UTF-8");
        return ExitCode::from(2);
    };
    if args == ["--help"] || args == ["-h"] {
        println!(
            "Usage: l400-ptf-create --id ID --name NAME --target-version VERSION --files SOURCE:ABSOLUTE_DEST[:MODE] ... --output PRIVATE_DIR/PACKAGE.tar.gz\nOptional: --origin-version VERSION --release-date YYYY-MM-DD\nRead-only inspection: l400-ptf-create --verify-staging PACKAGE.tar.gz\nCreates or inspects an unsigned staging archive for review. Does not sign, install or apply maintenance. Inspection does not authorize application."
        );
        return ExitCode::SUCCESS;
    }
    if args.first().is_some_and(|arg| arg == "--verify-staging") {
        if args.len() != 2 || args[1].is_empty() || args[1].starts_with("--") {
            eprintln!("PTF usage error: --verify-staging requires exactly one path; see --help");
            return ExitCode::from(2);
        }
        return match verify::verify(std::path::Path::new(&args[1])) {
            Ok(result) => {
                println!(
                    "Unsigned staging integrity PASS: id={} version={} files={} payload_bytes={} archive_sha256={}; signature=UNVERIFIED application=NOT_AUTHORIZED",
                    result.id,
                    result.version,
                    result.files,
                    result.payload_bytes,
                    result.archive_sha256
                );
                for file in result.payloads {
                    println!(
                        "Payload name={:?} destination={:?} mode={:04o} bytes={} sha256={}",
                        file.name, file.destination, file.mode, file.bytes, file.sha256
                    );
                }
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("PTF staging integrity failed: {error}");
                ExitCode::from(1)
            }
        };
    }
    let options = match options::Options::parse(&args) {
        Ok(options) => options,
        Err(error) => {
            eprintln!("PTF usage error: {error}; see --help");
            return ExitCode::from(2);
        }
    };
    match package::build(&options) {
        Ok(()) => {
            println!(
                "Unsigned staging archive created: {}",
                options.output.display()
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("PTF construction failed: {error}");
            ExitCode::from(1)
        }
    }
}
