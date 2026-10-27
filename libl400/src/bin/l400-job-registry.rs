//! Offline bytes in/out only. Never opens a scheduler, socket or catalog path.
use l400::scheduler::registry::cohort::{Candidate, Input};
use std::io::{self, Read, Write};
const MAX_INPUT: u64 = 3 * 16 * 1024 * 1024 + 65536;
fn main() {
    if let Err(e) = run() {
        eprintln!("l400-job-registry: {e}");
        std::process::exit(2);
    }
}
fn run() -> io::Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--help"] {
        println!(
            "l400-job-registry --cold-candidate < input.json > candidate.json\nInput: directory {{domain,device,inode}}, scheduler/sessions/pools JSON strings.\nOutput is an offline candidate only; no files are installed or activated.\nPreserve the complete original set. Directory metadata does not prove cold state.\nOther catalog definitions/log sidecars still require coordinated migration."
        );
        return Ok(());
    }
    if args != ["--cold-candidate"] {
        return Err(io::Error::other(
            "exactly --cold-candidate or --help required",
        ));
    }
    let mut bytes = Vec::new();
    io::stdin().take(MAX_INPUT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_INPUT {
        return Err(io::Error::other("cold input envelope capacity exceeded"));
    }
    // Typed envelope has no maps; serde rejects duplicate struct fields. Nested
    // documents are strings and each is checked by the coordinated codec.
    let input: Input = serde_json::from_slice(&bytes).map_err(io::Error::other)?;
    let candidate = Candidate::convert(input)?;
    let mut out = serde_json::to_vec(&candidate).map_err(io::Error::other)?;
    out.push(b'\n');
    io::stdout().lock().write_all(&out)
}
