//! Source-bound entry options; no filesystem, compiler or runtime operations.
use crate::build::Revision;
use l400_rpg_frontend::{Diagnostic, Program, native::entry::Bindings};

pub const MAX_BINDINGS: usize = 8192;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntrySpec {
    profile: String,
    prefix: String,
    source: Revision,
    parameters: Vec<String>,
    results: Vec<String>,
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
        let out = Self {
            profile: profile.into(),
            prefix: prefix.into(),
            source: Revision::of(source.as_bytes()),
            parameters: bindings.parameter_names().map(str::to_owned).collect(),
            results: bindings.result_names().map(str::to_owned).collect(),
        };
        if out.manifest().len() > MAX_BINDINGS {
            return Err(err("Entry bindings exceed8KiB"));
        }
        Ok(out)
    }
    pub fn manifest(&self) -> String {
        let names = |v: &[String]| {
            if v.is_empty() {
                "-".into()
            } else {
                v.join(",")
            }
        };
        format!(
            "L400RPGARGV1\nPROFILE {}\nPREFIX {}\nSOURCE_SHA256 {}\nPARAMETERS {}\nRESULTS {}\nEND\n",
            self.profile,
            self.prefix,
            self.source.hex(),
            names(&self.parameters),
            names(&self.results)
        )
    }
    pub fn from_manifest(text: &str) -> Result<Self, Error> {
        if text.len() > MAX_BINDINGS {
            return Err(err("Entry bindings exceed8KiB"));
        }
        let lines = text.split('\n').collect::<Vec<_>>();
        if lines.len() != 8
            || lines[0] != "L400RPGARGV1"
            || lines[6] != "END"
            || !lines[7].is_empty()
        {
            return Err(err("Invalid entry bindings envelope"));
        }
        let field = |n: usize, key: &str| {
            lines[n]
                .strip_prefix(key)
                .ok_or_else(|| err("Missing or unordered entry binding field"))
        };
        let profile = field(1, "PROFILE ")?;
        if !matches!(profile, "free" | "column") {
            return Err(err("Unknown entry profile"));
        }
        let prefix = field(2, "PREFIX ")?;
        if prefix.is_empty()
            || prefix.len() > 64
            || !prefix
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return Err(err("Invalid entry prefix"));
        }
        let source = Revision::from_hex(field(3, "SOURCE_SHA256 ")?)
            .map_err(|e| Error::Metadata(e.to_string()))?;
        let names = |value: &str| -> Result<Vec<String>, Error> {
            if value == "-" {
                return Ok(vec![]);
            }
            let names = value.split(',').map(str::to_owned).collect::<Vec<_>>();
            if names.len() > 64
                || names.iter().any(|n| {
                    n.is_empty()
                        || n.len() > 65
                        || !n.bytes().all(|b| {
                            b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_' || b == b'.'
                        })
                })
                || names
                    .iter()
                    .collect::<std::collections::BTreeSet<_>>()
                    .len()
                    != names.len()
            {
                return Err(err("Invalid/duplicate entry names"));
            }
            Ok(names)
        };
        let out = Self {
            profile: profile.into(),
            prefix: prefix.into(),
            source,
            parameters: names(field(4, "PARAMETERS ")?)?,
            results: names(field(5, "RESULTS ")?)?,
        };
        if out.manifest() != text {
            return Err(err("Noncanonical entry bindings"));
        }
        Ok(out)
    }
    pub fn prepare(&self, source: &str) -> Result<Program, Error> {
        if source.len() > 65536 || Revision::of(source.as_bytes()) != self.source {
            return Err(err("Source changed; recapture entry bindings"));
        }
        let program = compile(source, &self.profile)?;
        program
            .c_header(&self.prefix)
            .map_err(|e| Error::Metadata(e.message))?;
        let parameters = self
            .parameters
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>();
        let results = self.results.iter().map(String::as_str).collect::<Vec<_>>();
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
                &self.prefix,
                &self
                    .parameters
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>(),
                &self.results.iter().map(String::as_str).collect::<Vec<_>>(),
            )
            .map_err(Error::Source)
    }
    pub fn prefix(&self) -> &str {
        &self.prefix
    }
    pub fn profile(&self) -> &str {
        &self.profile
    }
}
