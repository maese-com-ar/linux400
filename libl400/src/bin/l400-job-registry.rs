//! Cold candidate conversion and private artifact package operations only.
//! Never opens/activates Scheduler, runtime, journal, catalog objects or sockets.
use l400::scheduler::registry::cohort::{
    Candidate, Input,
    capture::Capture,
    provision::{Choice, Prepared, Store},
};
use std::{
    io::{self, Read, Write},
    path::Path,
};
const MAX_INPUT: u64 = 3 * 16 * 1024 * 1024 + 65536;
fn main() {
    if let Err(e) = run() {
        eprintln!("l400-job-registry: {e}");
        std::process::exit(2);
    }
}
fn input() -> io::Result<Input> {
    let mut bytes = Vec::new();
    io::stdin().take(MAX_INPUT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_INPUT {
        return Err(io::Error::other("cold input envelope capacity exceeded"));
    }
    serde_json::from_slice(&bytes).map_err(io::Error::other)
}
fn output(value: &impl serde::Serialize) -> io::Result<()> {
    let mut bytes = serde_json::to_vec(value).map_err(io::Error::other)?;
    bytes.push(b'\n');
    io::stdout().lock().write_all(&bytes)
}
#[derive(serde::Serialize)]
struct Inspection<'a> {
    selection: &'a Choice,
    candidate: &'a Candidate,
    #[serde(skip_serializing_if = "Option::is_none")]
    source: Option<&'a l400::scheduler::registry::cohort::capture::Inventory>,
}
fn inspect(store: &mut Store) -> io::Result<()> {
    let selected = store.selected()?.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "Candidate package has no selected generation",
        )
    })?;
    output(&Inspection {
        selection: &selected.choice,
        candidate: selected.candidate(),
        source: selected.source(),
    })
}
fn run() -> io::Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["--help"] => {
            println!(
                "l400-job-registry --cold-candidate < input.json > candidate.json\n\
l400-job-registry --package-new NEW_PRIVATE_DIR < input.json\n\
l400-job-registry --package-replace PRIVATE_DIR EXPECTED_REV EXPECTED_GENERATION < input.json\n\
l400-job-registry --package-inspect PRIVATE_DIR\n\
l400-job-registry --package-capture NEW_ABSOLUTE_PRIVATE_DIR ABSOLUTE_SOURCE_ROOT < input.json\n\
l400-job-registry --package-replace-capture PRIVATE_DIR EXPECTED_REV EXPECTED_GENERATION ABSOLUTE_SOURCE_ROOT < input.json\n\
Input: directory {{domain,device,inode}}, scheduler/sessions/pools JSON strings.\n\
Optional catalog JSON string: exact *JOBD/*CLS/*RTGE definitions with pins and payloads; all declared dependencies and captured policies are checked.\n\
Output is an offline candidate only; never installed or activated. Package selection coordinates immutable candidate documents only.\n\
Preserve the complete original set. Directory metadata/digests do not prove cold state, authority or provenance.\n\
Omitted catalog keeps the original three-document scope. Capture reads the explicit owned source under the current OS identity, freezes catalog metadata and the complete bounded external batch file set; no runtime/session creation or writer is invoked.\n\
Capture requires an offline owner-controlled source; repeated observations do not prove physical quiescence. Captured attributes are evidence, never restored permissions or Approval. No rollback/replay/recovery or installed runtime opening.\n\
A command/output failure does not authorize repeating a selection; check its outcome separately. No generations are purged."
            );
            Ok(())
        }
        ["--cold-candidate"] => output(&Candidate::convert(input()?)?),
        ["--package-new", path] => {
            let prepared = Prepared::from_input(input()?)?; // validate before creating anything
            let mut store = Store::create(Path::new(path))?;
            store.provision(&prepared, None)?;
            inspect(&mut store)
        }
        ["--package-replace", path, revision, generation] => {
            let expected = Choice {
                revision: revision.parse().map_err(io::Error::other)?,
                generation: (*generation).into(),
            };
            let prepared = Prepared::from_input(input()?)?;
            let mut store = Store::open(Path::new(path))?;
            store.provision(&prepared, Some(&expected))?;
            inspect(&mut store)
        }
        ["--package-inspect", path] => inspect(&mut Store::open(Path::new(path))?),
        ["--package-capture", path, root] => {
            let prepared = Prepared::from_capture(Capture::from_root(Path::new(root), input()?)?)?;
            prepared.check_destination(Path::new(path))?;
            let mut store = Store::create(Path::new(path))?;
            store.provision(&prepared, None)?;
            inspect(&mut store)
        }
        [
            "--package-replace-capture",
            path,
            revision,
            generation,
            root,
        ] => {
            let expected = Choice {
                revision: revision.parse().map_err(io::Error::other)?,
                generation: (*generation).into(),
            };
            let prepared = Prepared::from_capture(Capture::from_root(Path::new(root), input()?)?)?;
            prepared.check_destination(Path::new(path))?;
            let mut store = Store::open(Path::new(path))?;
            store.provision(&prepared, Some(&expected))?;
            inspect(&mut store)
        }
        _ => Err(io::Error::other(
            "exact --cold-candidate, --package-new DIR, --package-replace DIR REV GENERATION, --package-inspect DIR or --help required",
        )),
    }
}
