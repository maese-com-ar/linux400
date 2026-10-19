mod options;
mod package;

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
        println!("Usage: l400-ptf-create --id ID --name NAME --target-version VERSION --files SOURCE:ABSOLUTE_DEST[:MODE] ... --output PRIVATE_DIR/PACKAGE.tar.gz\nOptional: --origin-version VERSION --release-date YYYY-MM-DD\nCreates an unsigned staging archive for review. Does not sign, install or apply maintenance.");
        return ExitCode::SUCCESS;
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
