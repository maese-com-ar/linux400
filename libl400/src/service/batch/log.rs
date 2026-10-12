//! Bounded command history, separate from the legacy final CALL output.
//! Intents/results describe observations, never an exactly-once effect receipt.
use super::*;
use serde::{Deserialize, Serialize};
use std::os::unix::fs::OpenOptionsExt;

const MAX_BYTES: usize = 256 * 1024;
const MAX_EVENTS: usize = 1024;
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
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct History {
    version: u32,
    number: u64,
    session: crate::scheduler::SessionId,
    events: Vec<Event>,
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
        if self.version != 1
            || self.number != number
            || &self.session != session
            || self.events.len() > MAX_EVENTS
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
    let file = match fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path(root, number))
    {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Ok(History {
                version: 1,
                number,
                session: session.clone(),
                events: vec![],
            });
        }
        Err(e) => return Err(e),
    };
    let m = file.metadata()?;
    if !m.is_file()
        || m.nlink() != 1
        || m.uid() != unsafe { libc::geteuid() }
        || m.mode() & 0o077 != 0
    {
        return Err(invalid("Unsafe job command history"));
    }
    let history: History =
        serde_json::from_slice(&crate::persistence::read_bounded(file, MAX_BYTES as u64)?)
            .map_err(invalid)?;
    history.validate(number, session)?;
    Ok(history)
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
    if history.events.len() + pending + if event.code.is_none() { 2 } else { 0 } > MAX_EVENTS {
        return Err(invalid(
            "Job command history capacity reached; no command dispatched",
        ));
    }
    event.sequence = history.events.len() as u64 + 1;
    if event.code.is_none() {
        event.request = event.sequence;
    }
    let sequence = event.sequence;
    history.events.push(event);
    history.validate(number, session)?;
    let bytes = serde_json::to_vec(&history).map_err(invalid)?;
    if bytes.len() > MAX_BYTES {
        return Err(invalid("Job command history exceeds byte capacity"));
    }
    crate::persistence::atomic_write(&path(root, number), &bytes, 0o600)?;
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
        };
        for i in 0..511u64 {
            let mut begin = intent("CALL", 0);
            begin.sequence = 2 * i + 1;
            begin.request = begin.sequence;
            let mut end = result(begin.sequence, "CALL", 0);
            end.sequence = 2 * i + 2;
            history.events.extend([begin, end]);
        }
        crate::persistence::atomic_write(
            &path(root.path(), 1),
            &serde_json::to_vec(&history).unwrap(),
            0o600,
        )
        .unwrap();
        let start = append(root.path(), 1, &session, intent("CALL", 0)).unwrap();
        let before = fs::read(path(root.path(), 1)).unwrap();
        assert!(append(root.path(), 1, &session, intent("CALL", 1)).is_err());
        assert_eq!(before, fs::read(path(root.path(), 1)).unwrap());
        append(root.path(), 1, &session, result(start, "CALL", 0)).unwrap();
        assert_eq!(events(root.path(), 1, &session).unwrap().len(), MAX_EVENTS);
    }
}
