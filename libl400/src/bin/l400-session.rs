use clap::Parser;
use l400::service::Client;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(about = "Persistent command session for the Linux/400 runtime")]
struct Args {
    #[arg(long)]
    socket: PathBuf,
    #[arg(long)]
    command: Option<String>,
    #[arg(long)]
    json: bool,
    /// Request structured result tables in addition to the command message.
    #[arg(long)]
    structured: bool,
}

fn execute(client: &mut Client, source: &str, json: bool, structured: bool) -> io::Result<bool> {
    let tokens = l400::cl::tokenize(source).map_err(io::Error::other)?;
    let Some(command) = tokens.first() else {
        return Ok(true);
    };
    let response = client.command_with_format(command, &tokens[1..], structured)?;
    let stdout = io::stdout();
    let mut stdout = stdout.lock();
    if json {
        serde_json::to_writer(&mut stdout, &response).map_err(io::Error::other)?;
        writeln!(stdout)?;
    } else {
        writeln!(stdout, "{} {}", response.code, response.message)?;
        if matches!(command.to_uppercase().as_str(), "SESSION" | "DSPLIBL")
            && let Some(session) = &response.session
        {
            writeln!(
                stdout,
                "JOB({}) USER({}) CURLIB({}) LIBL({})",
                session.job_id,
                session.profile,
                session.current_library,
                session.library_list.join(" ")
            )?;
        }
    }
    stdout.flush()?;
    Ok(response.succeeded())
}

fn run(args: Args) -> io::Result<bool> {
    let mut client = Client::connect(&args.socket)?;
    if let Some(command) = args.command {
        let success = execute(&mut client, &command, args.json, args.structured)?;
        // Preserve the original command's result, including its single JSON
        // response. The interactive stream below still requires SIGNOFF.
        if !command.trim().eq_ignore_ascii_case("SIGNOFF")
            && !client
                .command("SIGNOFF", &[])
                .is_ok_and(|reply| reply.succeeded())
        {
            eprintln!("Temporary storage retirement unconfirmed. Review the job log.");
        }
        return Ok(success);
    }
    let mut successful = execute(&mut client, "SESSION", args.json, args.structured)?;
    for line in io::stdin().lock().lines() {
        let line = line?;
        successful &= execute(&mut client, &line, args.json, args.structured)?;
        if line.trim().eq_ignore_ascii_case("SIGNOFF") {
            break;
        }
    }
    Ok(successful)
}

fn main() -> ExitCode {
    match run(Args::parse()) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(error) => {
            eprintln!("CPF9898 {error}");
            ExitCode::from(1)
        }
    }
}
