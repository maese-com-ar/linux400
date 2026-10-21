//! Bounded command history, separate from the legacy final CALL output.
//! Intents/results describe observations, never an exactly-once effect receipt.
use super::*;
use serde::{Deserialize, Serialize};
use std::os::unix::fs::OpenOptionsExt;

const MAX_BYTES: usize = 256 * 1024;
const MAX_EVENTS: usize = 1024;
const MAX_PAGES: usize = 16;
const MAX_HISTORY_EVENTS: usize = MAX_EVENTS * MAX_PAGES;
mod pages;
// Only this validated, pre-write intent refusal is known to have no effect.
// I/O failures (including filesystem ENOSPC/EDQUOT), corrupt state and result
// failures remain uncertain; neither their text nor ErrorKind authorizes reuse.
#[derive(Debug)]
struct IntentCapacity;
impl std::fmt::Display for IntentCapacity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Job command history capacity reached; no command dispatched")
    }
}
impl std::error::Error for IntentCapacity {}
pub(super) fn admission_refused(error: &io::Error) -> bool {
    error
        .get_ref()
        .is_some_and(|inner| inner.is::<IntentCapacity>())
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Event {
    pub sequence: u64,
    pub request: u64,
    pub command: String,
    pub depth: usize,
    pub code: Option<String>,
    pub reference: Option<u64>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct History {
    version: u32,
    number: u64,
    session: crate::scheduler::SessionId,
    events: Vec<Event>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pages: Vec<pages::PageRef>,
}
fn label(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 32
        && value
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}
impl History {
    fn validate(&self, number: u64, session: &crate::scheduler::SessionId) -> io::Result<()> {
        if !matches!(self.version, 1 | 2)
            || self.number != number
            || &self.session != session
            || self.events.len() > MAX_HISTORY_EVENTS
        {
            return Err(invalid(
                "Job command history identity/version/capacity mismatch",
            ));
        }
        let mut pending = BTreeMap::new();
        for (index, event) in self.events.iter().enumerate() {
            if event.sequence != index as u64 + 1
                || !label(&event.command)
                || event.depth > 32
                || event.reference == Some(0)
            {
                return Err(invalid("Invalid job command history event"));
            }
            if let Some(code) = &event.code {
                let start: &Event = pending
                    .remove(&event.request)
                    .ok_or_else(|| invalid("Orphan or duplicate job result"))?;
                if !label(code) || start.command != event.command || start.depth != event.depth {
                    return Err(invalid("Job result does not match its intent"));
                }
            } else if event.request != event.sequence
                || event.reference.is_some()
                || pending.insert(event.sequence, event).is_some()
            {
                return Err(invalid("Invalid job command intent"));
            }
        }
        Ok(())
    }
}
fn path(root: &Path, number: u64) -> std::path::PathBuf {
    root.join(format!(".scheduler/logs/{number}.events.json"))
}
fn read(root: &Path, number: u64, session: &crate::scheduler::SessionId) -> io::Result<History> {
    let mut history = match pages::bytes(&path(root, number)) {
        Ok(data) => {
            let h: History = serde_json::from_slice(&data).map_err(invalid)?;
            if h.pages.len() >= MAX_PAGES
                || h.events.len() > MAX_EVENTS
                || (h.version == 1 && !h.pages.is_empty())
                || (h.version == 2 && (h.pages.is_empty() || h.events.is_empty()))
            {
                return Err(invalid("Invalid job history page header"));
            }
            h
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => History {
            version: 1,
            number,
            session: session.clone(),
            events: vec![],
            pages: vec![],
        },
        Err(e) => return Err(e),
    };
    if history.number != number || &history.session != session {
        return Err(invalid("Job command history identity mismatch"));
    }
    let mut archived = Vec::new();
    for (index, reference) in history.pages.iter().enumerate() {
        archived.extend(pages::read(root, &history, index, reference)?);
    }
    archived.append(&mut history.events);
    history.events = archived;
    history.validate(number, session)?;
    // Also inspect pages outside the selected response. An interrupted publish
    // may leave exactly one immutable copy of the committed full active page.
    let prefix = format!("{number}.events.page-");
    for entry in fs::read_dir(root.join(".scheduler/logs"))? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let Some(suffix) = name.strip_prefix(&prefix) else {
            continue;
        };
        let index = suffix
            .strip_suffix(".json")
            .filter(|s| s.len() == 4 && s.bytes().all(|b| b.is_ascii_digit()))
            .ok_or_else(|| invalid("Unexpected job history page name"))?
            .parse::<usize>()
            .map_err(invalid)?;
        if index >= history.pages.len() {
            pages::verify_entry(root, &history, index)?;
        }
    }
    Ok(history)
}
fn write(root: &Path, h: &History) -> io::Result<()> {
    h.validate(h.number, &h.session)?;
    let mut header = h.clone();
    header.pages.clear();
    let archived = h.events.len().saturating_sub(1) / MAX_EVENTS;
    for index in 0..archived {
        header.pages.push(pages::publish(root, h, index)?);
    }
    header.version = if archived == 0 { 1 } else { 2 };
    header.events = h.events[archived * MAX_EVENTS..].to_vec();
    let data = serde_json::to_vec(&header).map_err(invalid)?;
    if data.len() > MAX_BYTES {
        return Err(invalid("Job command history header exceeds byte capacity"));
    }
    crate::persistence::atomic_write(&path(root, h.number), &data, 0o600)
}

pub(super) fn events(
    root: &Path,
    number: u64,
    session: &crate::scheduler::SessionId,
) -> io::Result<Vec<Event>> {
    Ok(read(root, number, session)?.events)
}
pub(super) fn append(
    root: &Path,
    number: u64,
    session: &crate::scheduler::SessionId,
    mut event: Event,
) -> io::Result<u64> {
    let mut history = read(root, number, session)?;
    // Reserve a result slot for every pending intent, including nested CALLs.
    let pending =
        history.events.iter().filter(|e| e.code.is_none()).count() * 2 - history.events.len();
    if history.events.len() + pending + if event.code.is_none() { 2 } else { 0 }
        > MAX_HISTORY_EVENTS
    {
        return Err(if event.code.is_none() {
            io::Error::other(IntentCapacity)
        } else {
            invalid("Job result history reservation inconsistent")
        });
    }
    event.sequence = history.events.len() as u64 + 1;
    if event.code.is_none() {
        event.request = event.sequence;
    }
    let sequence = event.sequence;
    history.events.push(event);
    history.validate(number, session)?;
    write(root, &history)?;
    Ok(sequence)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (tempfile::TempDir, crate::scheduler::SessionId) {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join(".scheduler/logs")).unwrap();
        (
            root,
            crate::scheduler::SessionId::try_from("a".repeat(32)).unwrap(),
        )
    }
    fn intent(command: &str, depth: usize) -> Event {
        Event {
            sequence: 0,
            request: 0,
            command: command.into(),
            depth,
            code: None,
            reference: None,
        }
    }
    fn result(start: u64, command: &str, depth: usize) -> Event {
        Event {
            sequence: 0,
            request: start,
            command: command.into(),
            depth,
            code: Some("CPF0000".into()),
            reference: None,
        }
    }
    fn seed(root: &Path, session: &crate::scheduler::SessionId, count: usize) -> History {
        let mut h = History {
            version: 1,
            number: 1,
            session: session.clone(),
            events: vec![],
            pages: vec![],
        };
        for i in 0..count / 2 {
            let mut begin = intent("CALL", 0);
            begin.sequence = (2 * i + 1) as u64;
            begin.request = begin.sequence;
            let mut end = result(begin.sequence, "CALL", 0);
            end.sequence = (2 * i + 2) as u64;
            h.events.extend([begin, end]);
        }
        write(root, &h).unwrap();
        h
    }
    #[test]
    fn batch_history_pages_legacy_and_inert_publish_survive_restart_without_adoption() {
        let (root, session) = fixture();
        let h = seed(root.path(), &session, MAX_EVENTS);
        let before = fs::read(path(root.path(), 1)).unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&before).unwrap()["version"],
            1
        );
        pages::publish(root.path(), &h, 0).unwrap(); // simulated stop before header commit
        assert_eq!(events(root.path(), 1, &session).unwrap().len(), MAX_EVENTS);
        assert_eq!(before, fs::read(path(root.path(), 1)).unwrap());
        let start = append(root.path(), 1, &session, intent("DSPLIBL", 0)).unwrap();
        append(root.path(), 1, &session, result(start, "DSPLIBL", 0)).unwrap();
        assert_eq!(
            events(root.path(), 1, &session).unwrap().len(),
            MAX_EVENTS + 2
        );
    }
    #[test]
    fn batch_history_pages_unexpected_orphan_and_missing_header_fail_without_repair() {
        let (root, session) = fixture();
        let h = seed(root.path(), &session, MAX_EVENTS * 2);
        let page = root.path().join(".scheduler/logs/1.events.page-0000.json");
        let data = fs::read(&page).unwrap();
        let header = fs::read(path(root.path(), 1)).unwrap();
        fs::write(&page, b"different").unwrap();
        assert!(events(root.path(), 1, &session).is_err());
        assert_eq!(fs::read(&page).unwrap(), b"different");
        fs::write(&page, data).unwrap();
        // A later full page is not a prefix of the current committed header.
        pages::publish(root.path(), &h, 1).unwrap();
        fs::remove_file(path(root.path(), 1)).unwrap();
        assert!(events(root.path(), 1, &session).is_err());
        assert!(!path(root.path(), 1).exists());
        crate::persistence::atomic_write(&path(root.path(), 1), &header, 0o600).unwrap();
        assert_eq!(
            events(root.path(), 1, &session).unwrap().len(),
            MAX_EVENTS * 2
        );
    }
    #[test]
    fn batch_history_pages_bind_job_session_index_and_reject_unsafe_page() {
        let (root, session) = fixture();
        seed(root.path(), &session, MAX_EVENTS + 2);
        let page = root.path().join(".scheduler/logs/1.events.page-0000.json");
        let data = fs::read(&page).unwrap();
        let mut h: History =
            serde_json::from_slice(&fs::read(path(root.path(), 1)).unwrap()).unwrap();
        for key in ["job", "number", "session"] {
            let mut value: serde_json::Value = serde_json::from_slice(&data).unwrap();
            value[key] = if key == "session" {
                serde_json::Value::String("b".repeat(32))
            } else {
                99.into()
            };
            let bad = serde_json::to_vec(&value).unwrap();
            fs::write(&page, &bad).unwrap();
            // Even a matching header digest cannot authorize a foreign page.
            h.pages[0].sha256 = pages::digest(&bad);
            crate::persistence::atomic_write(
                &path(root.path(), 1),
                &serde_json::to_vec(&h).unwrap(),
                0o600,
            )
            .unwrap();
            assert!(events(root.path(), 1, &session).is_err());
        }
        fs::write(&page, &data).unwrap();
        h.pages[0].sha256 = pages::digest(&data);
        crate::persistence::atomic_write(
            &path(root.path(), 1),
            &serde_json::to_vec(&h).unwrap(),
            0o600,
        )
        .unwrap();
        fs::hard_link(&page, root.path().join("page-alias")).unwrap();
        assert!(events(root.path(), 1, &session).is_err());
        assert!(append(root.path(), 1, &session, intent("CALL", 0)).is_err());
    }
    #[test]
    fn batch_history_pages_enforce_active_header_quota_and_never_replace_conflicts() {
        let (root, session) = fixture();
        let mut h = seed(root.path(), &session, MAX_EVENTS);
        let mut e = intent("CALL", 0);
        e.sequence = 1025;
        e.request = 1025;
        h.events.push(e);
        crate::persistence::atomic_write(
            &path(root.path(), 1),
            &serde_json::to_vec(&h).unwrap(),
            0o600,
        )
        .unwrap();
        assert!(events(root.path(), 1, &session).is_err());
        let page = root.path().join(".scheduler/logs/1.events.page-0000.json");
        crate::persistence::atomic_write(&page, b"unrelated", 0o600).unwrap();
        assert!(pages::publish(root.path(), &h, 0).is_err());
        assert_eq!(fs::read(page).unwrap(), b"unrelated");
    }
    #[test]
    fn batch_quota_isolation_classification_requires_typed_pre_write_intent_refusal() {
        let (root, session) = fixture();
        seed(root.path(), &session, MAX_HISTORY_EVENTS);
        let before = fs::read(path(root.path(), 1)).unwrap();
        let error = append(root.path(), 1, &session, intent("CALL", 0)).unwrap_err();
        assert!(admission_refused(&error));
        assert!(!admission_refused(&io::Error::other(error.to_string())));
        for errno in [libc::ENOSPC, libc::EDQUOT, libc::EIO] {
            assert!(!admission_refused(&io::Error::from_raw_os_error(errno)));
        }
        let result_error = append(root.path(), 1, &session, result(1, "CALL", 0)).unwrap_err();
        assert!(!admission_refused(&result_error));
        assert_eq!(before, fs::read(path(root.path(), 1)).unwrap());
    }
    #[test]
    fn batch_history_pages_keep_outer_result_slot_and_cross_page_link() {
        let (root, session) = fixture();
        let outer = append(root.path(), 1, &session, intent("CALL", 0)).unwrap();
        for _ in 0..520 {
            let inner = append(root.path(), 1, &session, intent("DSPLIBL", 1)).unwrap();
            append(root.path(), 1, &session, result(inner, "DSPLIBL", 1)).unwrap();
        }
        append(root.path(), 1, &session, result(outer, "CALL", 0)).unwrap();
        let all = events(root.path(), 1, &session).unwrap();
        assert_eq!(all.len(), 1042);
        assert_eq!(all[1023].sequence, 1024);
        assert!(all[1023].code.is_none());
        assert_eq!(all[1024].request, 1024);
        assert_eq!(all[1024].code.as_deref(), Some("CPF0000"));
        let header: serde_json::Value =
            serde_json::from_slice(&fs::read(path(root.path(), 1)).unwrap()).unwrap();
        assert_eq!(header["version"], 2);
        assert_eq!(header["pages"].as_array().unwrap().len(), 1);
        assert_eq!(header["events"].as_array().unwrap().len(), 18);
    }
    #[test]
    fn nested_intents_preserve_order_and_unresolved_call_without_replay() {
        let (root, session) = fixture();
        let outer = append(root.path(), 1, &session, intent("CALL", 0)).unwrap();
        let inner = append(root.path(), 1, &session, intent("SNDPGMMSG", 1)).unwrap();
        let mut end = result(inner, "SNDPGMMSG", 1);
        end.reference = Some(7);
        append(root.path(), 1, &session, end).unwrap();
        let restored = events(root.path(), 1, &session).unwrap();
        assert_eq!(restored.len(), 3);
        assert_eq!(restored[2].reference, Some(7));
        assert!(restored[0].code.is_none());
        assert_eq!(restored[0].request, outer);
        assert!(append(root.path(), 1, &session, result(inner, "SNDPGMMSG", 1)).is_err());
        assert!(append(root.path(), 1, &session, result(outer, "SNDPGMMSG", 0)).is_err());
        assert_eq!(events(root.path(), 1, &session).unwrap().len(), 3);
    }
    #[test]
    fn identity_corruption_and_unsafe_files_do_not_become_empty_history() {
        let (root, session) = fixture();
        append(root.path(), 1, &session, intent("CALL", 0)).unwrap();
        let other = crate::scheduler::SessionId::try_from("b".repeat(32)).unwrap();
        assert!(events(root.path(), 1, &other).is_err());
        let bytes = fs::read(path(root.path(), 1)).unwrap();
        let mut value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        value["events"][0]["sequence"] = 9.into();
        fs::write(path(root.path(), 1), serde_json::to_vec(&value).unwrap()).unwrap();
        assert!(events(root.path(), 1, &session).is_err());
        fs::write(path(root.path(), 1), bytes).unwrap();
        fs::hard_link(path(root.path(), 1), root.path().join("alias")).unwrap();
        assert!(events(root.path(), 1, &session).is_err());
    }
    #[test]
    fn capacity_reserves_results_and_refuses_new_intent_without_truncation() {
        let (root, session) = fixture();
        let mut history = History {
            version: 1,
            number: 1,
            session: session.clone(),
            events: vec![],
            pages: vec![],
        };
        for i in 0..(MAX_HISTORY_EVENTS / 2 - 1) as u64 {
            let mut begin = intent("CALL", 0);
            begin.sequence = 2 * i + 1;
            begin.request = begin.sequence;
            let mut end = result(begin.sequence, "CALL", 0);
            end.sequence = 2 * i + 2;
            history.events.extend([begin, end]);
        }
        write(root.path(), &history).unwrap();
        let start = append(root.path(), 1, &session, intent("CALL", 0)).unwrap();
        let before = fs::read(path(root.path(), 1)).unwrap();
        assert!(append(root.path(), 1, &session, intent("CALL", 1)).is_err());
        assert_eq!(before, fs::read(path(root.path(), 1)).unwrap());
        append(root.path(), 1, &session, result(start, "CALL", 0)).unwrap();
        assert_eq!(
            events(root.path(), 1, &session).unwrap().len(),
            MAX_HISTORY_EVENTS
        );
    }
}
