use clap::{Parser, Subcommand};
use l400::dtaq::backup;
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    about = "One quiescent sled DTAQ physical component; preserves allocator, no replay, signature or root checkpoint"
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
        queue: String,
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
    },
}
fn main() {
    let result = match Args::parse().operation {
        Operation::Capture {
            root,
            queue,
            output,
        } => backup::capture(&root, &queue, &output),
        Operation::Verify { input, sha256 } => backup::verify(&input, &sha256),
        Operation::Restore {
            root,
            input,
            sha256,
        } => backup::restore(&root, &input, &sha256),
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
