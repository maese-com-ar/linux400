//! Source-bound entry options; no filesystem, compiler or runtime operations.
use crate::build::Revision;
use l400_rpg_frontend::{Diagnostic, Program, native::entry::Bindings};

#[path = "../../libl400/src/compiler/rpg_descriptor.rs"]
pub mod descriptor;
use descriptor::EntryDescriptor;
pub use descriptor::MAX_BINDINGS;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntrySpec {
    descriptor: EntryDescriptor,
}
#[derive(Debug)]
pub enum Error {
    Metadata(String),
    Source(Diagnostic),
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Metadata(s) => f.write_str(s),
            Self::Source(d) => write!(f, "{d}"),
        }
    }
}
impl std::error::Error for Error {}
fn err(s: &str) -> Error {
    Error::Metadata(s.into())
}
fn compile(source: &str, profile: &str) -> Result<Program, Error> {
    if source.len() > 65536 {
        return Err(err("Source exceeds64KiB"));
    }
    match profile {
        "free" => Program::compile(source),
        "column" => Program::compile_fixed(source),
        _ => return Err(err("Profile must be explicit free or column")),
    }
    .map_err(Error::Source)
}
impl EntrySpec {
    pub fn capture(
        source: &str,
        profile: &str,
        prefix: &str,
        parameters: &[&str],
        results: &[&str],
    ) -> Result<Self, Error> {
        let program = compile(source, profile)?;
        program
            .c_header(prefix)
            .map_err(|e| Error::Metadata(e.message))?;
        let bindings = Bindings::for_program(&program, parameters, results)
            .map_err(|e| Error::Metadata(e.message))?;
        let descriptor = EntryDescriptor {
            profile: profile.into(),
            prefix: prefix.into(),
            source_sha256: Revision::of(source.as_bytes()).hex(),
            parameters: bindings.parameter_names().map(str::to_owned).collect(),
            results: bindings.result_names().map(str::to_owned).collect(),
        };
        descriptor.validate().map_err(Error::Metadata)?;
        Ok(Self { descriptor })
    }
    pub fn manifest(&self) -> String {
        self.descriptor.manifest()
    }
    pub fn from_manifest(text: &str) -> Result<Self, Error> {
        Ok(Self {
            descriptor: EntryDescriptor::from_manifest(text).map_err(Error::Metadata)?,
        })
    }
    pub fn prepare(&self, source: &str) -> Result<Program, Error> {
        if source.len() > 65536
            || Revision::of(source.as_bytes()).hex() != self.descriptor.source_sha256
        {
            return Err(err("Source changed; recapture entry bindings"));
        }
        let program = compile(source, &self.descriptor.profile)?;
        program
            .c_header(&self.descriptor.prefix)
            .map_err(|e| Error::Metadata(e.message))?;
        let parameters = self
            .descriptor
            .parameters
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>();
        let results = self
            .descriptor
            .results
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>();
        let b = Bindings::for_program(&program, &parameters, &results)
            .map_err(|e| Error::Metadata(e.message))?;
        if b.parameter_names().collect::<Vec<_>>() != parameters
            || b.result_names().collect::<Vec<_>>() != results
        {
            return Err(err("Entry names are not canonical"));
        }
        Ok(program)
    }
    pub fn linked_module(&self, source: &str) -> Result<String, Error> {
        self.prepare(source)?
            .emit_linked_entry_module(
                &self.descriptor.prefix,
                &self
                    .descriptor
                    .parameters
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>(),
                &self
                    .descriptor
                    .results
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>(),
            )
            .map_err(Error::Source)
    }
    pub fn prefix(&self) -> &str {
        &self.descriptor.prefix
    }
    pub fn profile(&self) -> &str {
        &self.descriptor.profile
    }
}
