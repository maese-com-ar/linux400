//! Private, durable wait attempts. An open process owns the live bit; reopen
//! interrupts stored Waiting records, never adopts or resends the application.
use crate::scheduler::SessionId;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs,
    io::{self, Read},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};
fn invalid(s: impl ToString) -> io::Error {
    io::Error::other(s.to_string())
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum State {
    Waiting,
    Answered,
    Timeout,
    Aborted,
    Interrupted,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Attempt {
    pub id: u64,
    pub job: u64,
    pub session: SessionId,
    pub uid: u32,
    pub profile: String,
    pub queue: String,
    pub queue_id: String,
    pub message: u64,
    pub state: State,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    version: u32,
    device: u64,
    inode: u64,
    next: u64,
    attempts: Vec<Attempt>,
}
pub(super) struct Store {
    directory: PathBuf,
    state: Snapshot,
    active: BTreeSet<u64>,
    poisoned: bool,
}
impl Store {
    pub(super) fn open(directory: &Path) -> io::Result<Self> {
        let m = fs::symlink_metadata(directory)?;
        let state = match fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(directory.join("waits.json"))
        {
            Ok(file) => {
                let f = file.metadata()?;
                if !f.is_file()
                    || f.nlink() != 1
                    || f.uid() != unsafe { libc::geteuid() }
                    || f.mode() & 0o077 != 0
                    || f.len() > 4 * 1024 * 1024
                {
                    return Err(invalid("Unsafe wait registry"));
                }
                let mut bytes = vec![];
                file.take(4 * 1024 * 1024 + 1).read_to_end(&mut bytes)?;
                serde_json::from_slice(&bytes).map_err(invalid)?
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Snapshot {
                version: 1,
                device: m.dev(),
                inode: m.ino(),
                next: 1,
                attempts: vec![],
            },
            Err(e) => return Err(e),
        };
        let mut store = Self {
            directory: directory.into(),
            state,
            active: BTreeSet::new(),
            poisoned: false,
        };
        store.healthy()?;
        store.validate(&store.state)?;
        if store
            .state
            .attempts
            .iter()
            .any(|a| a.state == State::Waiting)
        {
            let mut next = store.state.clone();
            for a in &mut next.attempts {
                if a.state == State::Waiting {
                    a.state = State::Interrupted;
                }
            }
            store.publish(next)?;
        }
        Ok(store)
    }
    fn validate(&self, state: &Snapshot) -> io::Result<()> {
        if state.version != 1
            || state.next == 0
            || state.device != self.state.device
            || state.inode != self.state.inode
            || state.attempts.len() > 4096
        {
            return Err(invalid("Invalid wait registry version/catalog/capacity"));
        }
        let mut previous = 0;
        let mut live = BTreeSet::new();
        for a in &state.attempts {
            let parts: Vec<_> = a.queue.split('/').collect();
            if a.id <= previous
                || a.id >= state.next
                || a.job == 0
                || a.message == 0
                || crate::object::validate_object_name(&a.profile).is_err()
                || parts.len() != 2
                || parts
                    .iter()
                    .any(|p| crate::object::validate_object_name(p).is_err())
                || a.queue_id.is_empty()
                || a.queue_id.len() > 128
                || !a.queue_id.bytes().all(|b| b.is_ascii_graphic())
                || a.state == State::Waiting && !live.insert(a.session.as_str())
            {
                return Err(invalid("Invalid wait attempt identity/order"));
            }
            previous = a.id;
        }
        Ok(())
    }
    pub(super) fn healthy(&self) -> io::Result<()> {
        let m = fs::symlink_metadata(&self.directory)?;
        if self.poisoned
            || !m.is_dir()
            || m.uid() != unsafe { libc::geteuid() }
            || m.mode() & 0o077 != 0
            || m.dev() != self.state.device
            || m.ino() != self.state.inode
        {
            return Err(invalid(
                "Wait registry unavailable or persistence uncertain; reopen explicitly",
            ));
        }
        Ok(())
    }
    fn publish(&mut self, next: Snapshot) -> io::Result<()> {
        self.publish_with(next, |p, b| crate::persistence::atomic_write(p, b, 0o600))
    }
    fn publish_with(
        &mut self,
        next: Snapshot,
        writer: impl FnOnce(&Path, &[u8]) -> io::Result<()>,
    ) -> io::Result<()> {
        self.healthy()?;
        self.validate(&next)?;
        let bytes = serde_json::to_vec(&next).map_err(invalid)?;
        if bytes.len() > 4 * 1024 * 1024 {
            return Err(invalid("Wait registry capacity exceeded"));
        }
        if let Err(e) = writer(&self.directory.join("waits.json"), &bytes) {
            self.poisoned = true;
            self.active.clear();
            return Err(e);
        }
        self.state = next;
        Ok(())
    }
    pub(super) fn begin(&mut self, mut attempt: Attempt) -> io::Result<u64> {
        self.healthy()?;
        let mut next = self.state.clone();
        attempt.id = next.next;
        attempt.state = State::Waiting;
        next.next = next
            .next
            .checked_add(1)
            .ok_or_else(|| invalid("Wait sequence exhausted"))?;
        let id = attempt.id;
        next.attempts.push(attempt);
        self.publish(next)?;
        self.active.insert(id);
        Ok(id)
    }
    pub(super) fn finish(&mut self, id: u64, state: State) -> io::Result<()> {
        self.active.remove(&id);
        self.healthy()?;
        if state == State::Waiting {
            return Err(invalid("Invalid terminal wait state"));
        }
        let mut next = self.state.clone();
        let a = next
            .attempts
            .iter_mut()
            .find(|a| a.id == id)
            .ok_or_else(|| invalid("Unknown wait attempt"))?;
        if a.state != State::Waiting {
            return Err(invalid("Wait already finished"));
        }
        a.state = state;
        self.publish(next)
    }
    pub(super) fn latest(
        &self,
        job: u64,
        session: &SessionId,
    ) -> io::Result<Option<(Attempt, bool)>> {
        self.healthy()?;
        Ok(self
            .state
            .attempts
            .iter()
            .rev()
            .find(|a| a.job == job && a.session == *session)
            .map(|a| (a.clone(), self.active.contains(&a.id))))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    fn fixture() -> (tempfile::TempDir, Store) {
        let r = tempfile::tempdir().unwrap();
        fs::set_permissions(r.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let s = Store::open(r.path()).unwrap();
        (r, s)
    }
    fn attempt(job: u64) -> Attempt {
        Attempt {
            id: 0,
            job,
            session: SessionId::try_from(format!("{job:032x}")).unwrap(),
            uid: 1001,
            profile: "TEST".into(),
            queue: "QSYS/FIXMSG".into(),
            queue_id: "fixture-queue".into(),
            message: job,
            state: State::Waiting,
        }
    }
    #[test]
    fn recovery_interrupts_live_attempt_and_preserves_terminal_history() {
        let (r, mut s) = fixture();
        let id = s.begin(attempt(1)).unwrap();
        let id2 = s.begin(attempt(2)).unwrap();
        s.finish(id2, State::Answered).unwrap();
        assert!(s.latest(1, &attempt(1).session).unwrap().unwrap().1);
        drop(s);
        let s = Store::open(r.path()).unwrap();
        assert_eq!(
            s.latest(1, &attempt(1).session).unwrap().unwrap(),
            (
                Attempt {
                    id,
                    state: State::Interrupted,
                    ..attempt(1)
                },
                false
            )
        );
        assert_eq!(
            s.latest(2, &attempt(2).session).unwrap().unwrap().0.state,
            State::Answered
        );
        assert!(!s.latest(2, &attempt(2).session).unwrap().unwrap().1);
    }
    #[test]
    fn session_isolation_duplicate_active_wait_and_terminal_lifecycle() {
        let (_r, mut s) = fixture();
        let id = s.begin(attempt(1)).unwrap();
        assert!(s.begin(attempt(1)).is_err());
        assert!(s.latest(2, &attempt(1).session).unwrap().is_none());
        s.finish(id, State::Timeout).unwrap();
        assert!(s.finish(id, State::Answered).is_err());
        let next = s.begin(attempt(1)).unwrap();
        assert!(next > id);
        s.finish(next, State::Aborted).unwrap();
        assert!(!s.latest(1, &attempt(1).session).unwrap().unwrap().1);
    }
    #[test]
    fn uncertain_write_after_replace_blocks_queries_and_never_resends() {
        let (r, mut s) = fixture();
        s.begin(attempt(1)).unwrap();
        let mut next = s.state.clone();
        next.attempts[0].state = State::Answered;
        assert!(
            s.publish_with(next, |p, b| {
                crate::persistence::atomic_write(p, b, 0o600)?;
                Err(invalid("injected uncertain replace"))
            })
            .is_err()
        );
        assert!(s.latest(1, &attempt(1).session).is_err());
        assert!(s.begin(attempt(2)).is_err());
        drop(s);
        let s = Store::open(r.path()).unwrap();
        assert_eq!(
            s.latest(1, &attempt(1).session).unwrap().unwrap().0.state,
            State::Answered
        );
        assert!(!s.latest(1, &attempt(1).session).unwrap().unwrap().1);
    }
    #[test]
    fn corruption_aliases_and_foreign_catalog_are_not_repaired() {
        let (r, mut s) = fixture();
        s.begin(attempt(1)).unwrap();
        drop(s);
        let p = r.path().join("waits.json");
        let bytes = fs::read(&p).unwrap();
        let (other, other_store) = fixture();
        drop(other_store);
        fs::write(other.path().join("waits.json"), &bytes).unwrap();
        assert!(Store::open(other.path()).is_err());
        fs::hard_link(&p, r.path().join("alias")).unwrap();
        assert!(Store::open(r.path()).is_err());
        fs::remove_file(r.path().join("alias")).unwrap();
        fs::write(&p, b"{}").unwrap();
        assert!(Store::open(r.path()).is_err());
        assert_eq!(fs::read(&p).unwrap(), b"{}");
    }
}
