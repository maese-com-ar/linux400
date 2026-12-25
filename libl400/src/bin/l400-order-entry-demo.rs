//! Install the original reference application's bounded order-entry increment.
use clap::Parser;
use l400::orders::kit::{Options, provision};
use std::{path::PathBuf, process::ExitCode};

#[derive(Parser)]
#[command(
    about = "Check or install the ORDAPP order-entry source kit through the configured runtime"
)]
struct Args {
    #[arg(long)]
    source_dir: PathBuf,
    /// Create a NEW ORDAPP namespace; no adoption, overwrite or automatic repair.
    #[arg(long)]
    install: bool,
    /// Include exact-group LF lookup sources and objects; still NEW ORDAPP only.
    #[arg(long)]
    with_search: bool,
    /// Provision ORDOUT and the durable close-report ledger for ENDRUN REPORT.
    #[arg(long)]
    with_report: bool,
    /// Include the DDS order-entry subfile and the RPG line amount program.
    #[arg(long)]
    with_forms: bool,
    /// Compile the closed order report (GnuCOBOL, C and cataloged PRTF).
    #[arg(long)]
    with_daily: bool,
}

fn main() -> ExitCode {
    let args = Args::parse();
    let options = Options {
        search: args.with_search,
        report: args.with_report,
        forms: args.with_forms,
        daily: args.with_daily,
    };
    match provision(&args.source_dir, options, args.install) {
        Ok(report) => {
            println!("{report}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(1)
        }
    }
}
