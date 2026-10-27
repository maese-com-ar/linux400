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

    /// Whole external log-directory content supplied as data, never a live
    /// reader. Unknown/transient entries fail rather than disappear from a
    /// proposed capture. Raw output is preserved and hashed, not authenticated.
    pub fn validate_external_batch_files(
        &self,
        files: &std::collections::BTreeMap<String, Vec<u8>>,
    ) -> io::Result<()> {
        let checked = Self::convert(Input {
            directory: self.directory.clone(),
            scheduler: self.scheduler.clone(),
            sessions: self.sessions.clone(),
            pools: self.pools.clone(),
            catalog: self.catalog.clone(),
        })?;
        let state = Registry::read(checked.scheduler.as_bytes())?;
        let bindings: sessions::Record =
            serde_json::from_str(&checked.sessions).map_err(invalid)?;
        let mut headers = std::collections::BTreeMap::new();
        let mut pages =
            std::collections::BTreeMap::<u64, std::collections::BTreeMap<usize, &[u8]>>::new();
        let mut total = 0usize;
        if files.len() > 4096 {
            return Err(invalid("External batch file count exceeded"));
        }
        for (name, data) in files {
            total = total
                .checked_add(data.len())
                .ok_or_else(|| invalid("External bytes overflow"))?;
            if total > 16 * 1024 * 1024 {
                return Err(invalid(
                    "External batch capture byte capacity exceeded; no truncation",
                ));
            }
            let (number, suffix) = name
                .split_once('.')
                .ok_or_else(|| invalid("Unknown external batch entry"))?;
            let number: u64 = number.parse().map_err(invalid)?;
            if !name.starts_with(&format!("{number}."))
                || number == 0
                || !state.snapshot().jobs.contains_key(&number)
            {
                return Err(invalid("Noncanonical or unknown external batch job number"));
            }
            let binding = bindings.bindings.iter().find(|b| b.number == number);
            match suffix {
                "log" => {
                    if data.len() > 256 * 1024 {
                        return Err(invalid("Final batch log exceeds existing bound"));
                    }
                }
                "events.json" => {
                    headers.insert(number, data.as_slice());
                }
                _ if suffix.starts_with("events.page-") => {
                    let n = suffix
                        .strip_prefix("events.page-")
                        .unwrap()
                        .strip_suffix(".json")
                        .filter(|s| s.len() == 4 && s.bytes().all(|b| b.is_ascii_digit()))
                        .ok_or_else(|| invalid("Invalid external batch page name"))?;
                    pages
                        .entry(number)
                        .or_default()
                        .insert(n.parse().map_err(invalid)?, data);
                }
                _ => {
                    let session = suffix
                        .strip_suffix(".native-output")
                        .ok_or_else(|| invalid("Unknown external batch entry; not discarded"))?;
                    if binding.is_none_or(|b| b.session.as_str() != session) {
                        return Err(invalid(
                            "Native output has no exact durable session binding",
                        ));
                    }
                }
            }
        }
        for (&number, header) in &headers {
            let binding = bindings
                .bindings
                .iter()
                .find(|b| b.number == number)
                .ok_or_else(|| invalid("Batch history without durable session binding"))?;
            crate::service::inspect_complete_batch_log(
                number,
                &binding.session,
                header,
                pages
                    .get(&number)
                    .unwrap_or(&std::collections::BTreeMap::new()),
            )?;
        }
        if pages.keys().any(|n| !headers.contains_key(n)) {
            return Err(invalid("External page without header; no adoption"));
        }
        Ok(())
    }
}
