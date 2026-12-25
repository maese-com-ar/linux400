//! Exact data definitions attached to the existing cohort, never catalog
//! installation, authority, Approval or a generic sidecar/archive interface.
use super::*;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Kind {
    #[serde(rename = "*CLS")]
    Class,
    #[serde(rename = "*JOBD")]
    Jobd,
    #[serde(rename = "*RTGE")]
    Routing,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Definition {
    pub kind: Kind,
    pub reference: crate::scheduler::DefinitionRef,
    /// Exact original JSON bytes as UTF-8, including whitespace. Its digest is
    /// pinned by reference; reserializing the payload would change that pin.
    pub payload: String,
}
pub(crate) fn unique_payload(bytes: &[u8]) -> io::Result<()> {
    unique::document(bytes)
}
pub(super) fn canonical(bytes: &str, state: &Snapshot) -> io::Result<String> {
    if bytes.len() as u64 > MAX_STATE_BYTES {
        return Err(invalid("Cohort catalog capacity exceeded"));
    }
    unique::document(bytes.as_bytes())?;
    let mut definitions: Vec<Definition> = serde_json::from_str(bytes).map_err(invalid)?;
    if definitions.len() > 4096 {
        return Err(invalid("Cohort catalog definition count exceeded"));
    }
    crate::service::validate_cohort_catalog(&definitions, state)?;
    definitions.sort_by(|a, b| a.reference.spec.cmp(&b.reference.spec));
    let result = serde_json::to_string(&definitions).map_err(invalid)?;
    if result.len() as u64 > MAX_STATE_BYTES {
        return Err(invalid("Canonical cohort catalog capacity exceeded"));
    }
    Ok(result)
}

#[cfg(test)]
pub(crate) mod tests;
