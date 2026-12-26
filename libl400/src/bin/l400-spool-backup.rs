use clap::{Parser, Subcommand};
use l400::spool::backup;
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    about = "Quiescent spool/writer component backup; no external effects, replay or root checkpoint"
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
        #[arg(long)]
        root: PathBuf,
        #[arg(long)]
        input: PathBuf,
        #[arg(long)]
        sha256: String,
        /// Recover captured private empty OUTQs; libraries must already match.
        #[arg(long)]
        restore_queues: bool,
        /// Recover missing private library containers with captured OUTQs only.
        #[arg(long, requires = "restore_queues")]
        restore_libraries: bool,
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
            restore_queues,
            restore_libraries,
        } => {
            if restore_libraries {
                backup::restore_with_libraries(&root, &input, &sha256)
            } else if restore_queues {
                backup::restore_with_queues(&root, &input, &sha256)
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
