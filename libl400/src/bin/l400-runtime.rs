use clap::Parser;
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
    /// Require the root-owned loader report; stop admission when protection is lost.
    #[arg(long)]
    kernel_status: Option<PathBuf>,
    /// Administrator-owned compiler configuration for source member compilation.
    #[arg(long)]
    toolchain_config: Option<PathBuf>,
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
    if let Some(config) = &args.database_config {
        service = service.with_database(config)?;
    }
    if let Some(config) = &args.toolchain_config {
        service = service.with_toolchain(config)?;
    }
    println!("Linux/400 runtime ready: {}", args.socket.display());
    service.run(&STOP)
}
