//! RPG producer configuration and request transport, without compilation/execution.
use super::rpg_descriptor::{EntryDescriptor, sha256_text};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    ffi::OsString,
    io,
    path::{Path, PathBuf},
};

pub const COMMAND: &str = "CRTRPGPGM";
pub const BINDINGS_FILE: &str = "entry.bindings";
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Toolchain {
    pub compiler: PathBuf,
    pub rustc: PathBuf,
    pub frontend_rlib: PathBuf,
    pub frontend_dependencies: PathBuf,
    pub frontend_sha256: String,
    pub runtime_rlib: PathBuf,
    pub runtime_dependencies: PathBuf,
    pub runtime_sha256: String,
}
impl Toolchain {
    /// The service supplies its existing administrator-controlled path policy.
    /// This does not activate a toolchain or relax any path/identity requirements.
    pub fn canonicalize(
        self,
        mut trusted: impl FnMut(&Path, bool) -> io::Result<PathBuf>,
    ) -> io::Result<Self> {
        if !sha256_text(&self.frontend_sha256) || !sha256_text(&self.runtime_sha256) {
            return Err(io::Error::other(
                "RPG libraries require canonical SHA256 pins",
            ));
        }
        Ok(Self {
            compiler: trusted(&self.compiler, false)?,
            rustc: trusted(&self.rustc, false)?,
            frontend_rlib: trusted(&self.frontend_rlib, false)?,
            frontend_dependencies: trusted(&self.frontend_dependencies, true)?,
            runtime_rlib: trusted(&self.runtime_rlib, false)?,
            runtime_dependencies: trusted(&self.runtime_dependencies, true)?,
            frontend_sha256: self.frontend_sha256,
            runtime_sha256: self.runtime_sha256,
        })
    }
    /// Extra argv for the existing --input/--output worker; never shell text.
    pub fn arguments(&self) -> Vec<OsString> {
        let mut result = vec!["--bindings".into(), BINDINGS_FILE.into()];
        for (name, value) in [
            ("--frontend-rlib", self.frontend_rlib.as_os_str()),
            (
                "--frontend-dependencies",
                self.frontend_dependencies.as_os_str(),
            ),
            ("--frontend-sha256", self.frontend_sha256.as_ref()),
            ("--runtime-rlib", self.runtime_rlib.as_os_str()),
            (
                "--runtime-dependencies",
                self.runtime_dependencies.as_os_str(),
            ),
            ("--runtime-sha256", self.runtime_sha256.as_ref()),
            ("--rustc", self.rustc.as_os_str()),
        ] {
            result.push(name.into());
            result.push(value.into());
        }
        result
    }
}

pub fn validate_options(command: &str, fields: &BTreeMap<String, String>) -> Result<(), String> {
    if command != COMMAND {
        if ["PARMVAR", "RESULTVAR", "RCDSRCFILE", "RCDSRCMBR"]
            .iter()
            .any(|k| fields.contains_key(*k))
        {
            return Err("PARMVAR/RESULTVAR apply only to CRTRPGPGM".into());
        }
        return Ok(());
    }
    if ["INCSRCFILE", "INCSRCMBR", "MODULE", "ENTRY"]
        .iter()
        .any(|k| fields.contains_key(*k))
    {
        return Err("RPG producer does not support includes or module binding".into());
    }
    descriptor(fields, &"0".repeat(64)).map(|_| ())
}

/// Capture options and the already authorized source digest. Language parsing
/// stays in rpg400c under the existing worker, never in the service daemon.
pub fn descriptor(
    fields: &BTreeMap<String, String>,
    source_sha256: &str,
) -> Result<EntryDescriptor, String> {
    let profile =
        match fields
            .get("SRCFMT")
            .map(|v| v.to_ascii_uppercase())
            .as_deref()
            .unwrap_or("*FREE")
        {
            "*FREE" => "free",
            "*COLUMN" => "column",
            _ => return Err(
                "RPG SRCFMT requires *FREE or *COLUMN; traditional fixed RPG is not implemented"
                    .into(),
            ),
        };
    let list = |key: &str| -> Result<Vec<String>, String> {
        match fields.get(key) {
            None => Ok(vec![]),
            Some(v) if v.eq_ignore_ascii_case("*NONE") => Ok(vec![]),
            Some(v) => {
                let names = v
                    .split_whitespace()
                    .map(str::to_ascii_uppercase)
                    .collect::<Vec<_>>();
                if names.is_empty() {
                    return Err(format!("{key} requires names or *NONE"));
                }
                Ok(names)
            }
        }
    };
    let record = fields.contains_key("RCDSRCFILE") || fields.contains_key("RCDSRCMBR");
    if record
        && (profile != "free"
            || !fields.contains_key("RCDSRCFILE")
            || !fields.contains_key("RCDSRCMBR")
            || fields.contains_key("RPTSRCFILE")
            || fields.contains_key("RPTSRCMBR"))
    {
        return Err("RCDSRCFILE/RCDSRCMBR require free RPG records, no report profile".into());
    }
    let out = EntryDescriptor {
        profile: if record { "records" } else { profile }.into(),
        prefix: "rpgentry".into(),
        source_sha256: source_sha256.into(),
        parameters: list("PARMVAR")?,
        results: list("RESULTVAR")?,
    };
    out.validate()?;
    Ok(out)
}
