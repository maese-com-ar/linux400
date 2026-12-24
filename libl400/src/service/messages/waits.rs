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
fn validate_snapshot(state: &Snapshot, device: u64, inode: u64) -> io::Result<()> {
    if state.version != 1
        || state.next == 0
        || state.device != device
        || state.inode != inode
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
fn decode_backup(bytes: &[u8], binding: (u64, u64)) -> io::Result<Snapshot> {
    if bytes.len() > 4 * 1024 * 1024 {
        return Err(invalid("Wait backup exceeds4MiB"));
    }
    let state: Snapshot = serde_json::from_slice(bytes).map_err(invalid)?;
    validate_snapshot(&state, binding.0, binding.1)?;
    Ok(state)
}
pub(super) fn inspect_backup(
    bytes: &[u8],
    binding: (u64, u64),
) -> io::Result<crate::service::MessageWaitArchiveInfo> {
    let state = decode_backup(bytes, binding)?;
    Ok(crate::service::MessageWaitArchiveInfo {
        next: state.next,
        attempts: state
            .attempts
            .iter()
            .map(|a| crate::service::MessageWaitArchiveEntry {
                id: a.id,
                job: a.job,
                session: a.session.as_str().into(),
                uid: a.uid,
                profile: a.profile.clone(),
                queue: a.queue.clone(),
                queue_id: a.queue_id.clone(),
                message: a.message,
                state: format!("{:?}", a.state),
            })
            .collect(),
    })
}
pub(super) fn rebind_backup(
    bytes: &[u8],
    source: (u64, u64),
    target: (u64, u64),
) -> io::Result<Vec<u8>> {
    let mut state = decode_backup(bytes, source)?;
    state.device = target.0;
    state.inode = target.1;
    validate_snapshot(&state, target.0, target.1)?;
    let bytes = serde_json::to_vec(&state).map_err(invalid)?;
    if bytes.len() > 4 * 1024 * 1024 {
        return Err(invalid("Rebound waits exceed4MiB"));
    }
    Ok(bytes)
}
pub(super) struct Store {
    directory: PathBuf,
    mount_device: u64,
    state: Snapshot,
    active: BTreeSet<u64>,
    poisoned: bool,
}
impl Store {
    pub(super) fn open(directory: &Path) -> io::Result<Self> {
        let m = fs::symlink_metadata(directory)?;
        let device = crate::persistence::directory_device(directory, &m)?;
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
                device,
                inode: m.ino(),
                next: 1,
                attempts: vec![],
            },
            Err(e) => return Err(e),
        };
        if state.device != device {
            return Err(invalid("Wait registry catalog device changed"));
        }
        let mut store = Self {
            directory: directory.into(),
            mount_device: m.dev(),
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
        validate_snapshot(state, self.state.device, self.state.inode)
    }
    pub(super) fn healthy(&self) -> io::Result<()> {
        let m = fs::symlink_metadata(&self.directory)?;
        if self.poisoned
            || !m.is_dir()
            || m.uid() != unsafe { libc::geteuid() }
            || m.mode() & 0o077 != 0
            || m.dev() != self.mount_device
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
    pub(super) fn has_queue_references(&mut self, queue_id: &str) -> io::Result<bool> {
        let result = self
            .healthy()
            .and_then(|()| self.persisted_queue_references(queue_id));
        if result.is_err() {
            self.poisoned = true;
            self.active.clear();
        }
        result
    }
    fn persisted_queue_references(&self, queue_id: &str) -> io::Result<bool> {
        let file = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(self.directory.join("waits.json"));
        let file = match file {
            Ok(file) => Some(file),
            Err(e)
                if e.kind() == io::ErrorKind::NotFound
                    && self.state.attempts.is_empty()
                    && self.state.next == 1 =>
            {
                None
            }
            Err(e) => return Err(e),
        };
        if let Some(file) = file {
            let m = file.metadata()?;
            if !m.is_file()
                || m.nlink() != 1
                || m.uid() != unsafe { libc::geteuid() }
                || m.mode() & 0o077 != 0
                || m.len() > 4 * 1024 * 1024
            {
                return Err(invalid("Unsafe wait registry; no queue removal"));
            }
            let bytes = crate::persistence::read_bounded(file, 4 * 1024 * 1024)?;
            let persisted: Snapshot = serde_json::from_slice(&bytes).map_err(invalid)?;
            self.validate(&persisted)?;
            if serde_json::to_vec(&persisted).map_err(invalid)?
                != serde_json::to_vec(&self.state).map_err(invalid)?
            {
                return Err(invalid(
                    "Wait registry changed outside open store; no queue removal",
                ));
            }
        }
        Ok(self.state.attempts.iter().any(|a| a.queue_id == queue_id))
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
    fn destruction_preflight_retains_terminal_waits_and_rejects_missing_changed_or_unsafe_registry()
    {
        let (r, mut s) = fixture();
        assert!(!s.has_queue_references("unused").unwrap());
        let id = s.begin(attempt(7)).unwrap();
        s.finish(id, State::Timeout).unwrap();
        assert!(s.has_queue_references("fixture-queue").unwrap());
        assert!(!s.has_queue_references("unused").unwrap());
        let path = r.path().join("waits.json");
        let bytes = fs::read(&path).unwrap();
        for bad in 0..5 {
            match bad {
                0 => fs::write(&path, b"corrupt").unwrap(),
                1 => {
                    let mut changed = s.state.clone();
                    changed.next += 1;
                    fs::write(&path, serde_json::to_vec(&changed).unwrap()).unwrap();
                }
                2 => fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap(),
                3 => fs::remove_file(&path).unwrap(),
                _ => fs::set_permissions(r.path(), fs::Permissions::from_mode(0o755)).unwrap(),
            }
            assert!(s.has_queue_references("unused").is_err());
            assert!(s.begin(attempt(8)).is_err());
            if bad == 2 {
                assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o644);
            }
            if bad == 4 {
                assert_eq!(fs::metadata(r.path()).unwrap().mode() & 0o777, 0o755);
            }
            fs::set_permissions(r.path(), fs::Permissions::from_mode(0o700)).unwrap();
            fs::write(&path, &bytes).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
            assert!(s.has_queue_references("unused").is_err());
            drop(s);
            s = Store::open(r.path()).unwrap();
            assert!(s.has_queue_references("fixture-queue").unwrap());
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

#[cfg(test)]
mod backup_tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    fn image(binding: (u64, u64)) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({"version":1,"device":binding.0,"inode":binding.1,"next":2,"attempts":[{"id":1,"job":1,"session":"00000000000000000000000000000001","uid":1000,"profile":"AGENT","queue":"QSYS/QSYSOPR","queue_id":"queue","message":1,"state":"Waiting"}]})).unwrap()
    }
    fn write(path: &Path, bytes: &[u8]) {
        fs::write(path, bytes).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
    }
    #[test]
    fn explicit_rebind_preserves_attempt_and_normal_open_still_rejects_old_anchor_then_interrupts()
    {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("source");
        let target = root.path().join("target");
        for p in [&source, &target] {
            fs::create_dir(p).unwrap();
            fs::set_permissions(p, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let from = source.metadata().map(|m| (m.dev(), m.ino())).unwrap();
        let to = target.metadata().map(|m| (m.dev(), m.ino())).unwrap();
        let bytes = image(from);
        write(&source.join("waits.json"), &bytes);
        write(&target.join("waits.json"), &bytes);
        assert!(Store::open(&target).is_err());
        assert_eq!(fs::read(target.join("waits.json")).unwrap(), bytes);
        let rebound = rebind_backup(&bytes, from, to).unwrap();
        assert_eq!(
            inspect_backup(&bytes, from).unwrap(),
            inspect_backup(&rebound, to).unwrap()
        );
        assert_eq!(
            inspect_backup(&rebound, to).unwrap().attempts[0].state,
            "Waiting"
        );
        write(&target.join("waits.json"), &rebound);
        let store = Store::open(&target).unwrap();
        assert_eq!(store.state.attempts[0].state, State::Interrupted);
        assert_eq!(store.state.next, 2);
        assert!(store.active.is_empty());
        assert_eq!(fs::read(source.join("waits.json")).unwrap(), bytes);
    }
    #[test]
    fn inspection_and_rebind_reject_wrong_anchor_invalid_records_duplicates_and_capacity() {
        let bytes = image((1, 2));
        assert!(inspect_backup(&bytes, (1, 3)).is_err());
        assert!(rebind_backup(&bytes, (1, 3), (2, 4)).is_err());
        for case in 0..5 {
            let mut v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            match case {
                0 => v["version"] = serde_json::json!(2),
                1 => v["next"] = serde_json::json!(1),
                2 => v["attempts"][0]["job"] = serde_json::json!(0),
                3 => v["attempts"][0]["queue"] = serde_json::json!("../Q"),
                _ => v["unknown"] = serde_json::json!(1),
            }
            assert!(inspect_backup(&serde_json::to_vec(&v).unwrap(), (1, 2)).is_err());
        }
        let duplicate = String::from_utf8(bytes.clone()).unwrap().replacen(
            "\"next\":2",
            "\"next\":2,\"next\":2",
            1,
        );
        assert!(inspect_backup(duplicate.as_bytes(), (1, 2)).is_err());
        assert!(inspect_backup(&vec![b' '; 4 * 1024 * 1024 + 1], (1, 2)).is_err());
    }
}
