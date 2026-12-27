use clap::Parser;
use std::io::{self, Write};
use std::os::fd::AsFd;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

static STOP: AtomicBool = AtomicBool::new(false);
extern "C" fn stop(_: libc::c_int) {
    STOP.store(true, Ordering::Relaxed);
}

#[derive(Parser)]
#[command(about = "Linux/400 authenticated local runtime (integration prototype)")]
struct Args {
    #[arg(long)]
    root: PathBuf,
    #[arg(long)]
    socket: PathBuf,
    #[arg(long)]
    database_config: Option<PathBuf>,
    /// Read database configuration to EOF from a private supervisor pipe on stdin.
    #[arg(long, conflicts_with = "database_config")]
    database_config_stdin: bool,
    /// Check every public command against QSYS and the authenticated job identity.
    #[arg(long)]
    require_command_catalog: bool,
    /// Require the root-owned loader report; stop admission when protection is lost.
    #[arg(long)]
    kernel_status: Option<PathBuf>,
    /// Require a delegated cgroup v2 subtree for native workers in each job.
    #[arg(long, requires = "kernel_status")]
    job_cgroups: bool,
    /// Send one readiness record to the launching supervisor on stdout.
    #[arg(long)]
    notify_ready: bool,
    /// Administrator-owned compiler configuration for source member compilation.
    #[arg(long)]
    toolchain_config: Option<PathBuf>,
    /// Finite Linux batch preview ceiling; default30, independent of client waits.
    #[arg(long, default_value_t = 30, value_parser = clap::value_parser!(u64).range(1..=120))]
    batch_execution_seconds: u64,
}

fn main() -> std::io::Result<()> {
    let args = Args::parse();
    // Set before accepting clients; no per-request process environment mutation.
    unsafe {
        libc::umask(0o077);
        libc::signal(libc::SIGTERM, stop as *const () as libc::sighandler_t);
        libc::signal(libc::SIGINT, stop as *const () as libc::sighandler_t);
    }
    let mut service = match args.kernel_status {
        Some(path) => {
            l400::service::Service::bind_with_kernel_policy(&args.root, &args.socket, &path)?
        }
        None => l400::service::Service::bind(&args.root, &args.socket)?,
    };
    if args.require_command_catalog {
        service = service.with_command_catalog();
    }
    if args.job_cgroups {
        service = service.with_job_cgroups()?;
    }
    if let Some(config) = &args.database_config {
        service = service.with_database(config)?;
    } else if args.database_config_stdin {
        let pipe = io::stdin().as_fd().try_clone_to_owned()?;
        service = service.with_database_pipe(pipe.into())?;
    }
    if let Some(config) = &args.toolchain_config {
        service = service.with_toolchain(config)?;
    }
    service = service.with_batch_execution_seconds(args.batch_execution_seconds)?;
    service.run_with_ready(&STOP, || {
        let mut out = io::stdout().lock();
        if args.notify_ready {
            out.write_all(b"L400READY1\n")?;
        } else {
            writeln!(out, "Linux/400 runtime ready: {}", args.socket.display())?;
        }
        out.flush()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn database_input_is_explicit_and_exclusive() {
        let base = [
            "runtime",
            "--root",
            "/tmp/test-root",
            "--socket",
            "/tmp/test.sock",
        ];
        assert!(!Args::try_parse_from(base).unwrap().database_config_stdin);
        let pipe = base.into_iter().chain(["--database-config-stdin"]);
        assert!(
            Args::try_parse_from(pipe.clone())
                .unwrap()
                .database_config_stdin
        );
        assert!(Args::try_parse_from(pipe.chain(["--database-config", "config"])).is_err());
    }

    #[test]
    fn default_budget_and_finite_override_are_explicit_host_arguments() {
        let default = Args::try_parse_from([
            "runtime",
            "--root",
            "/tmp/test-root",
            "--socket",
            "/tmp/test.sock",
        ])
        .unwrap();
        assert_eq!(default.batch_execution_seconds, 30);
        assert!(!default.job_cgroups);
        assert!(
            Args::try_parse_from([
                "runtime",
                "--root",
                "/tmp/test-root",
                "--socket",
                "/tmp/test.sock",
                "--job-cgroups"
            ])
            .is_err()
        );
        for value in ["0", "121", "18446744073709551615"] {
            assert!(
                Args::try_parse_from([
                    "runtime",
                    "--root",
                    "/tmp/test-root",
                    "--socket",
                    "/tmp/test.sock",
                    "--batch-execution-seconds",
                    value
                ])
                .is_err()
            );
        }
        let override_ = Args::try_parse_from([
            "runtime",
            "--root",
            "/tmp/test-root",
            "--socket",
            "/tmp/test.sock",
            "--batch-execution-seconds",
            "45",
        ])
        .unwrap();
        assert_eq!(override_.batch_execution_seconds, 45);
    }
}
