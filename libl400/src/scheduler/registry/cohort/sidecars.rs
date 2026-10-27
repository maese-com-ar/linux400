//! Read-only committed component checking. This neither extends the package
//! format nor selects/copies external files, captures a live directory or grants
//! authority. Unreferenced/partially published pages are outside this API.
use super::*;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CommittedBatchLog {
    pub number: u64,
    pub session: crate::scheduler::SessionId,
    pub events: usize,
    pub pending_requests: usize,
    pub archived_pages: usize,
    pub header_sha256: String,
    pub page_sha256: Vec<String>,
}
impl Candidate {
    /// Checks only caller-supplied committed bytes against the whole validated
    /// cohort and its durable session association. No identity/authority is
    /// inferred from hashes, claimed IDs or this data-only report.
    pub fn validate_committed_batch_log(
        &self,
        number: u64,
        header: &[u8],
        pages: &[&[u8]],
    ) -> io::Result<CommittedBatchLog> {
        let checked = Self::convert(Input {
            directory: self.directory.clone(),
            scheduler: self.scheduler.clone(),
            sessions: self.sessions.clone(),
            pools: self.pools.clone(),
            catalog: self.catalog.clone(),
        })?;
        let bindings: sessions::Record =
            serde_json::from_str(&checked.sessions).map_err(invalid)?;
        let binding = bindings
            .bindings
            .iter()
            .find(|b| b.number == number)
            .ok_or_else(|| invalid("Committed job log has no exact cohort session association"))?;
        crate::service::inspect_committed_batch_log(number, &binding.session, header, pages)
    }
}
