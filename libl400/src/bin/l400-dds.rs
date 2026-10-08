use clap::{Parser, ValueEnum};
use std::{io::Read, path::PathBuf, process::ExitCode};

#[derive(Clone, Copy, ValueEnum)]
enum Kind {
    Pf,
    Lf,
}

#[derive(Parser)]
#[command(about = "Compile a DDS file definition through the Linux/400 runtime")]
struct Args {
    #[arg(short, long)]
    input: PathBuf,
    #[arg(long)]
    file: String,
    #[arg(long, value_enum)]
    kind: Kind,
    #[arg(long)]
    socket: Option<PathBuf>,
    #[arg(long)]
    check: bool,
}

fn run(args: Args) -> Result<(), Box<dyn std::error::Error>> {
    let mut source = String::new();
    std::fs::File::open(&args.input)?
        .take(65537)
        .read_to_string(&mut source)?;
    let definition = l400::dds::parse(&source)?;
    if matches!(args.kind, Kind::Lf) != definition.base.is_some() {
        return Err("DDS definition does not match --kind".into());
    }
    if args.check {
        println!("DDS definition accepted: {}", definition.format);
        return Ok(());
    }
    let mut session = match args.socket {
        Some(path) => l400::service::RuntimeSession::new(path),
        None => l400::service::RuntimeSession::configured()
            .ok_or("--socket or L400_RUNTIME_SOCKET is required")?,
    };
    let response = session.command(
        match args.kind {
            Kind::Pf => "CRTPF",
            Kind::Lf => "CRTLF",
        },
        &[
            format!("FILE({})", l400::cl::quote_value(&args.file)),
            format!("DDS({})", l400::cl::quote_value(&source)),
        ],
    )?;
    if !response.succeeded() {
        return Err(format!("{} {}", response.code, response.message).into());
    }
    println!("{} {}", response.code, response.message);
    Ok(())
}
fn main() -> ExitCode {
    match run(Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("l400-dds: {e}");
            ExitCode::from(1)
        }
    }
}
