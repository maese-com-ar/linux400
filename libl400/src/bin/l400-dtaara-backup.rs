use clap::{Parser, Subcommand};
use l400::data_area_backup as backup;
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    about = "One cold typed data area; exact CHAR/LGL/DEC, private existing library; no signature, remap or system checkpoint"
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
        area: String,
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
        Operation::Capture { root, area, output } => backup::capture(&root, &area, &output),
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
