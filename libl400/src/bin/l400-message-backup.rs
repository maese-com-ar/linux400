use clap::{Parser, Subcommand};
use l400::messaging::backup;
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    about = "Quiescent messages/waits with referenced MSGQ/MSGF; explicit catalog recovery requires matching libraries"
)]
struct Args {
    #[command(subcommand)]
    operation: Operation,
}
#[derive(Subcommand)]
enum Operation {
    Capture {
        #[arg(long)]
        root: PathBuf,
        #[arg(long)]
        output: PathBuf,
    },
    Verify {
        #[arg(long)]
        input: PathBuf,
        #[arg(long)]
        sha256: String,
    },
    Restore {
        /// Restore absent referenced private MSGFs with messages via catalog recovery.
        #[arg(long)]
        restore_msgf: bool,
        /// Restore absent referenced private empty MSGQs; combine with --restore-msgf as needed.
        #[arg(long)]
        restore_msgq: bool,
        #[arg(long)]
        root: PathBuf,
        #[arg(long)]
        input: PathBuf,
        #[arg(long)]
        sha256: String,
    },
}
fn main() {
    let result = match Args::parse().operation {
        Operation::Capture { root, output } => backup::capture(&root, &output),
        Operation::Verify { input, sha256 } => backup::verify(&input, &sha256),
        Operation::Restore {
            root,
            input,
            sha256,
            restore_msgf,
            restore_msgq,
        } => backup::restore_with_catalog(&root, &input, &sha256, restore_msgf, restore_msgq),
    };
    match result {
        Ok(summary) => println!(
            "{}",
            serde_json::to_string(&summary).expect("scalar summary")
        ),
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}
