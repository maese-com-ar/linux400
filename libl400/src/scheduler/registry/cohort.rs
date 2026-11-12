//! Coordinated byte-only cold candidate for state, sessions and pool metadata.
//! This codec performs no I/O. `provision` persists private candidate packages,
//! never admission, scheduler opening, physical quiescence proof or activation.
pub mod capture;
pub mod catalog;
/// Pure operational proposals over the existing documents, never activation.
pub mod operational;
pub mod provision;
pub mod sidecars;
use super::*;
use crate::scheduler::{pools, sessions};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Existing scheduler directory identity, supplied by the offline owner. These
/// values are comparison inputs, never evidence of authentication/quiescence.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Directory {
    pub domain: PathBuf,
    pub device: u64,
    pub inode: u64,
}
/// JSON documents remain strings so duplicate members cannot disappear in an
/// untyped intermediate map. Missing sidecars are not inferred to be empty.
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    pub directory: Directory,
    pub scheduler: String,
    pub sessions: String,
    pub pools: String,
    /// Optional exact definition payloads. Absence preserves the original
    /// three-document scope; it must never be reported as a complete catalog.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catalog: Option<String>,
}
#[derive(Clone, Debug, Serialize)]
pub struct Digests {
    pub scheduler: String,
    pub sessions: String,
    pub pools: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalog: Option<String>,
}
#[derive(Clone, Serialize)]
pub struct Candidate {
    pub candidate_version: u32,
    pub directory: Directory,
    pub input_sha256: Digests,
    pub output_sha256: Digests,
    pub scheduler: String,
    pub sessions: String,
    pub pools: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalog: Option<String>,
}
fn digests(scheduler: &str, sessions: &str, pools: &str, catalog: Option<&str>) -> Digests {
    Digests {
        scheduler: crate::spool::digest(scheduler.as_bytes()),
        sessions: crate::spool::digest(sessions.as_bytes()),
        pools: crate::spool::digest(pools.as_bytes()),
        catalog: catalog.map(|s| crate::spool::digest(s.as_bytes())),
    }
}
impl Candidate {
    /// Validates all inputs before producing any output. Preserves session IDs,
    /// directory binding, job contexts, process receipts and logical pool state.
    /// Optional catalog payloads close exact JOBD/class/routing dependencies;
    /// omitted payloads retain the original limited scope. External history/log
    /// bytes and installed metadata/authority are never included or activated.
    pub fn convert(input: Input) -> io::Result<Self> {
        let Input {
            directory,
            scheduler,
            sessions,
            pools,
            catalog,
        } = input;
        for bytes in [&scheduler, &sessions, &pools] {
            if bytes.len() as u64 > MAX_STATE_BYTES {
                return Err(invalid("Cold cohort document capacity exceeded"));
            }
            unique::document(bytes.as_bytes())?;
        }
        let before: Snapshot = serde_json::from_str(&scheduler).map_err(invalid)?;
        before.validate()?;
        // Registry performs canonical numeric key checks and cold-state checks.
        let registry = Registry::read(scheduler.as_bytes())?;
        let catalog_target = catalog
            .as_deref()
            .map(|bytes| catalog::canonical(bytes, registry.snapshot()))
            .transpose()?;
        let target = registry.encode_cold()?;
        let mut bindings: sessions::Record = serde_json::from_str(&sessions).map_err(invalid)?;
        if bindings.device != directory.device || bindings.inode != directory.inode {
            return Err(invalid("Session sidecar scheduler directory mismatch"));
        }
        bindings.validate(&before)?;
        if before.version == super::super::VERSION {
            for binding in &mut bindings.bindings {
                binding.queue = format!("QSYS/{}", binding.queue);
            }
        }
        bindings.validate(registry.snapshot())?;
        let session_target = serde_json::to_vec(&bindings).map_err(invalid)?;
        if session_target.len() as u64 > MAX_STATE_BYTES {
            return Err(invalid("Cold session output capacity exceeded"));
        }
        let pool_target = pools::qualify_cold(
            pools.as_bytes(),
            &before,
            registry.snapshot(),
            &directory.domain,
        )?;
        let output = |b| String::from_utf8(b).map_err(invalid);
        let input_sha256 = digests(&scheduler, &sessions, &pools, catalog.as_deref());
        let scheduler = output(target)?;
        let sessions = output(session_target)?;
        let pools = output(pool_target)?;
        Ok(Self {
            candidate_version: if catalog_target.is_some() { 2 } else { 1 },
            directory,
            input_sha256,
            output_sha256: digests(&scheduler, &sessions, &pools, catalog_target.as_deref()),
            scheduler,
            sessions,
            pools,
            catalog: catalog_target,
        })
    }
}

#[cfg(test)]
mod tests;
