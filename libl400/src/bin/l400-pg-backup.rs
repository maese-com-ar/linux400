use clap::{Parser, Subcommand};
use l400::postgres::backup::{self, Limits};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    about = "Private PostgreSQL component snapshots and fresh-database restore; no replay or filesystem checkpoint"
)]
struct Args {
    #[command(subcommand)]
    operation: Operation,
}
#[derive(Subcommand)]
enum Operation {
    Capture {
        #[arg(long)]
        config: PathBuf,
        #[arg(long)]
        output: PathBuf,
        #[arg(long, default_value = "pg_dump")]
        pg_dump: PathBuf,
        #[arg(long, default_value_t = 300)]
        seconds: u64,
        #[arg(long, default_value_t = 1_073_741_824)]
        max_bytes: u64,
    },
    Verify {
        #[arg(long)]
        input: PathBuf,
    },
    Restore {
        #[arg(long)]
        config: PathBuf,
        #[arg(long)]
        input: PathBuf,
        #[arg(long, default_value = "pg_restore")]
        pg_restore: PathBuf,
        #[arg(long, default_value_t = 300)]
        seconds: u64,
        #[arg(long, default_value_t = 1_073_741_824)]
        max_bytes: u64,
    },
}
fn main() {
    let result = match Args::parse().operation {
        Operation::Capture {
            config,
            output,
            pg_dump,
            seconds,
            max_bytes,
        } => backup::capture(&config, &output, &pg_dump, Limits { seconds, max_bytes }),
        Operation::Verify { input } => backup::verify(&input),
        Operation::Restore {
            config,
            input,
            pg_restore,
            seconds,
            max_bytes,
        } => backup::restore(&config, &input, &pg_restore, Limits { seconds, max_bytes }),
    };
    match result {
        Ok(_) => {
            println!("PostgreSQL component operation verified; no replay or filesystem guarantee")
        }
        Err(error) => {
            eprintln!("{}", error.detail());
            std::process::exit(1);
        }
    }
}
