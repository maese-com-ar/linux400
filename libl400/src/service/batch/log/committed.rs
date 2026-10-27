//! In-memory validation of the existing committed header and referenced pages.
//! No filesystem, publishing, crash test, orphan adoption, repair or replay.
use super::*;
use crate::scheduler::registry::cohort::sidecars::CommittedBatchLog;

fn shape(h: &History, number: u64, session: &crate::scheduler::SessionId) -> io::Result<()> {
    if h.number != number || &h.session != session {
        return Err(invalid("Job command history identity mismatch"));
    }
    if h.pages.len() >= MAX_PAGES
        || h.events.len() > MAX_EVENTS
        || (h.version == 1 && !h.pages.is_empty())
        || (h.version == 2 && (h.pages.is_empty() || h.events.is_empty()))
    {
        return Err(invalid("Invalid job history page header"));
    }
    if !matches!(h.version, 1 | 2) {
        return Err(invalid(
            "Job command history identity/version/capacity mismatch",
        ));
    }
    Ok(())
}
pub(super) fn header(
    bytes: &[u8],
    number: u64,
    session: &crate::scheduler::SessionId,
) -> io::Result<History> {
    if bytes.len() > MAX_BYTES {
        return Err(invalid("Job history header byte capacity exceeded"));
    }
    let h: History = serde_json::from_slice(bytes).map_err(invalid)?;
    shape(&h, number, session)?;
    Ok(h)
}
// Shared with the real reader. The supplied loader is the only I/O boundary;
// inspect below supplies slices only and never calls the filesystem reader.
pub(super) fn assemble(
    mut h: History,
    number: u64,
    session: &crate::scheduler::SessionId,
    mut load: impl FnMut(&History, usize, &pages::PageRef) -> io::Result<Vec<Event>>,
) -> io::Result<History> {
    shape(&h, number, session)?;
    let mut events = Vec::new();
    for (index, reference) in h.pages.iter().enumerate() {
        events.extend(load(&h, index, reference)?);
    }
    events.append(&mut h.events);
    h.events = events;
    h.validate(number, session)?;
    Ok(h)
}
pub(crate) fn inspect(
    number: u64,
    session: &crate::scheduler::SessionId,
    bytes: &[u8],
    referenced_pages: &[&[u8]],
) -> io::Result<CommittedBatchLog> {
    let h = header(bytes, number, session)?;
    if h.pages.len() != referenced_pages.len() {
        return Err(invalid(
            "Exact referenced-page set required; no omitted or orphan adoption",
        ));
    }
    let archived_pages = h.pages.len();
    let h = assemble(h, number, session, |h, index, reference| {
        pages::decode(referenced_pages[index], h, index, reference)
    })?;
    let intents = h.events.iter().filter(|e| e.code.is_none()).count();
    let results = h.events.len() - intents;
    Ok(CommittedBatchLog {
        number,
        session: session.clone(),
        events: h.events.len(),
        pending_requests: intents - results,
        archived_pages,
        header_sha256: pages::digest(bytes),
        page_sha256: referenced_pages.iter().map(|p| pages::digest(p)).collect(),
    })
}

/// Validates the complete caller-supplied page set for this header, including
/// the one exact retained copy already accepted by the existing reader. It
/// reports that copy as data; it never adopts it into the committed page list.
pub(crate) fn inspect_complete(
    number: u64,
    session: &crate::scheduler::SessionId,
    bytes: &[u8],
    all_pages: &BTreeMap<usize, &[u8]>,
) -> io::Result<CommittedBatchLog> {
    let h = header(bytes, number, session)?;
    let committed = (0..h.pages.len())
        .map(|n| {
            all_pages
                .get(&n)
                .copied()
                .ok_or_else(|| invalid("Missing declared batch page"))
        })
        .collect::<io::Result<Vec<_>>>()?;
    let report = inspect(number, session, bytes, &committed)?;
    let h = assemble(h, number, session, |h, n, r| {
        pages::decode(committed[n], h, n, r)
    })?;
    for (&index, data) in all_pages.range(h.pages.len()..) {
        pages::verify_bytes(&h, index, data)?;
    }
    Ok(report)
}

#[cfg(test)]
mod tests;
