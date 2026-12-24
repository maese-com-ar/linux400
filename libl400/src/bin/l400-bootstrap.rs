use clap::Parser;
use l400::{bootstrap_l400_root, resolve_l400_root};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser, Debug)]
#[command(
    name = "l400-bootstrap",
    about = "Provisiona bibliotecas y objetos base de Linux/400"
)]
struct Args {
    #[arg(long, value_name = "PATH")]
    root: Option<PathBuf>,

    #[arg(long)]
    quiet: bool,
    /// Print the finite preliminary command plan only; no filesystem changes.
    #[arg(long, conflicts_with_all = ["verify_preliminary", "root", "quiet"])]
    plan_preliminary: bool,
    /// Readonly metadata preflight, never build review/admission or activation.
    #[arg(long, requires = "root", conflicts_with = "quiet")]
    verify_preliminary: bool,
}

fn main() -> ExitCode {
    let args = Args::parse();
    if args.plan_preliminary {
        return match l400::bootstrap::preliminary::plan()
            .and_then(|p| serde_json::to_string_pretty(&p).map_err(std::io::Error::other))
        {
            Ok(json) => {
                println!("{json}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("l400-bootstrap plan: {e}");
                ExitCode::FAILURE
            }
        };
    }
    let root = args.root.unwrap_or_else(resolve_l400_root);
    if args.verify_preliminary {
        return match l400::bootstrap::preliminary::inspect(&root) {
            Ok(report) => match serde_json::to_string_pretty(&report) {
                Ok(json) => {
                    println!("{json}");
                    if report.metadata_matches {
                        ExitCode::SUCCESS
                    } else {
                        ExitCode::FAILURE
                    }
                }
                Err(e) => {
                    eprintln!("l400-bootstrap inspect: {e}");
                    ExitCode::FAILURE
                }
            },
            Err(e) => {
                eprintln!("l400-bootstrap inspect: {e}");
                ExitCode::FAILURE
            }
        };
    }

    // Provision like the authenticated service, even when a rescue or
    // installation shell uses 0022. Never chmod an existing library.
    unsafe {
        let inherited = libc::umask(0o077);
        libc::umask(inherited | 0o077);
    }
    match bootstrap_l400_root(&root) {
        Ok(report) => {
            if !args.quiet {
                println!("Linux/400 bootstrap root={}", report.root.display());
                println!("created={}", report.created.len());
                println!("existing={}", report.existing.len());
                for item in report.created {
                    println!("created {}", item);
                }
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("l400-bootstrap: {error}");
            ExitCode::FAILURE
        }
    }
}
