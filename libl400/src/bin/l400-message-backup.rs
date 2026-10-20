use clap::{Parser, Subcommand};
use l400::messaging::backup;
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    about = "Quiescent messages/waits and live MSGF observations; restore requires independently restored catalog"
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
        } => {
            if restore_msgf {
                backup::restore_with_definitions(&root, &input, &sha256)
            } else {
                backup::restore(&root, &input, &sha256)
            }
        }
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
