//! Durable executor-session associations. This trusted core grants no visibility.
use super::{JobContext, JobState, Snapshot, invalid};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs, io,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct SessionId(String);
impl TryFrom<String> for SessionId {
    type Error = io::Error;
    fn try_from(value: String) -> io::Result<Self> {
        if value.len() != 32
            || !value
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            || value.bytes().all(|b| b == b'0')
        {
            return Err(invalid("Invalid runtime session identifier"));
        }
        Ok(Self(value))
    }
}
impl From<SessionId> for String {
    fn from(id: SessionId) -> String {
        id.0
    }
}
impl SessionId {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionBinding {
    pub number: u64,
    pub session: SessionId,
    pub queue: String,
    pub context: JobContext,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub database_context: Option<bool>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::scheduler) struct Record {
    pub(in crate::scheduler) version: u32,
    pub(in crate::scheduler) device: u64,
    pub(in crate::scheduler) inode: u64,
    pub(in crate::scheduler) bindings: Vec<SessionBinding>,
}
impl Record {
    pub(in crate::scheduler) fn validate(&self, state: &Snapshot) -> io::Result<()> {
        if !matches!(self.version, 1 | 2)
            || (self.version == 1 && self.bindings.iter().any(|b| b.database_context.is_some()))
            || self.bindings.len() > state.jobs.len()
        {
            return Err(invalid("Invalid session binding version/catalog/capacity"));
        }
        let mut numbers = BTreeSet::new();
        let mut sessions = BTreeSet::new();
        for binding in &self.bindings {
            let job = state
                .jobs
                .get(&binding.number)
                .ok_or_else(|| invalid("Session binding has no scheduled job"))?;
            if !numbers.insert(binding.number)
                || !sessions.insert(binding.session.as_str())
                || binding.context != job.context
                || binding.queue != job.queue
                || matches!(
                    job.state,
                    JobState::Queued | JobState::Held | JobState::Cancelled
                )
            {
                return Err(invalid(
                    "Session binding differs from immutable job context or attempt",
                ));
            }
        }
        Ok(())
    }
}

impl Record {
    pub(in crate::scheduler) fn prepare_binding(
        &self,
        state: &Snapshot,
        number: u64,
        id: SessionId,
        context: &JobContext,
        database_context: Option<bool>,
    ) -> io::Result<Option<(Self, Vec<u8>)>> {
        state.validate()?;
        self.validate(state)?;
        let job = state
            .jobs
            .get(&number)
            .ok_or_else(|| invalid("Unknown scheduled job"))?;
        if job.context != *context {
            return Err(invalid(
                "Executor identity/context differs from submitted job",
            ));
        }
        if let Some(previous) = self.bindings.iter().find(|b| b.number == number) {
            return if previous.session == id && previous.database_context == database_context {
                Ok(None)
            } else {
                Err(invalid(
                    "Job already bound to another session; never adopt or retry",
                ))
            };
        }
        if job.state != JobState::Starting {
            return Err(invalid(
                "Session must bind to a durable Starting claim before execution",
            ));
        }
        let mut next = self.clone();
        next.version = 2;
        next.bindings.push(SessionBinding {
            number,
            session: id,
            queue: job.queue.clone(),
            context: context.clone(),
            database_context,
        });
        next.validate(state)?;
        let bytes = serde_json::to_vec(&next).map_err(invalid)?;
        if bytes.len() as u64 > super::MAX_STATE_BYTES {
            return Err(invalid("Session binding capacity exceeded"));
        }
        Ok(Some((next, bytes)))
    }
}

pub(super) struct Bindings {
    mount_device: u64,
    directory: PathBuf,
    record: Record,
    poisoned: bool,
}
impl Bindings {
    pub(super) fn open(directory: &Path, state: &Snapshot) -> io::Result<Self> {
        let metadata = fs::symlink_metadata(directory)?;
        let device = crate::persistence::directory_device(directory, &metadata)?;
        let path = directory.join("sessions.json");
        let record = match fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)
        {
            Ok(file) => {
                let m = file.metadata()?;
                if !m.is_file()
                    || m.nlink() != 1
                    || m.uid() != unsafe { libc::geteuid() }
                    || m.mode() & 0o077 != 0
                    || m.len() > super::MAX_STATE_BYTES
                {
                    return Err(invalid("Unsafe session bindings file"));
                }
                let bytes = crate::persistence::read_bounded(file, super::MAX_STATE_BYTES)?;
                serde_json::from_slice(&bytes).map_err(invalid)?
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Record {
                version: 2,
                device,
                inode: metadata.ino(),
                bindings: vec![],
            },
            Err(e) => return Err(e),
        };
        if record.device != device {
            return Err(invalid("Session binding catalog changed"));
        }
        let store = Self {
            mount_device: metadata.dev(),
            directory: directory.into(),
            record,
            poisoned: false,
        };
        store.healthy()?;
        store.validate(&store.record, state)?;
        Ok(store)
    }
    pub(super) fn healthy(&self) -> io::Result<()> {
        if self.poisoned {
            return Err(invalid(
                "Session binding persistence uncertain; reopen and reconcile without relaunch",
            ));
        }
        let m = fs::symlink_metadata(&self.directory)?;
        if !m.is_dir()
            || m.uid() != unsafe { libc::geteuid() }
            || m.mode() & 0o077 != 0
            || m.dev() != self.mount_device
            || m.ino() != self.record.inode
        {
            return Err(invalid("Session binding catalog changed"));
        }
        Ok(())
    }
    fn validate(&self, record: &Record, state: &Snapshot) -> io::Result<()> {
        if record.device != self.record.device || record.inode != self.record.inode {
            return Err(invalid("Invalid session binding catalog"));
        }
        record.validate(state)
    }
    pub(super) fn get(&self, number: u64) -> io::Result<Option<&SessionBinding>> {
        self.healthy()?;
        Ok(self.record.bindings.iter().find(|b| b.number == number))
    }
    pub(super) fn bind(
        &mut self,
        state: &Snapshot,
        number: u64,
        id: SessionId,
        context: &JobContext,
    ) -> io::Result<()> {
        self.bind_with(state, number, id, context, |path, bytes| {
            crate::persistence::atomic_write(path, bytes, 0o600)
        })
    }
    fn bind_with(
        &mut self,
        state: &Snapshot,
        number: u64,
        id: SessionId,
        context: &JobContext,
        write: impl FnOnce(&Path, &[u8]) -> io::Result<()>,
    ) -> io::Result<()> {
        self.bind_database_with(state, number, id, context, None, write)
    }
    pub(super) fn bind_database(
        &mut self,
        state: &Snapshot,
        number: u64,
        id: SessionId,
        context: &JobContext,
        database: bool,
    ) -> io::Result<()> {
        self.bind_database_with(state, number, id, context, Some(database), |path, bytes| {
            crate::persistence::atomic_write(path, bytes, 0o600)
        })
    }
    fn bind_database_with(
        &mut self,
        state: &Snapshot,
        number: u64,
        id: SessionId,
        context: &JobContext,
        database_context: Option<bool>,
        write: impl FnOnce(&Path, &[u8]) -> io::Result<()>,
    ) -> io::Result<()> {
        self.healthy()?;
        self.validate(&self.record, state)?;
        let Some((next, bytes)) =
            self.record
                .prepare_binding(state, number, id, context, database_context)?
        else {
            return Ok(());
        };
        if let Err(e) = write(&self.directory.join("sessions.json"), &bytes) {
            self.poisoned = true;
            return Err(e);
        }
        self.record = next;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scheduler::tests::{fixture, submit};
    fn id(n: u32) -> SessionId {
        SessionId::try_from(format!("{n:032x}")).unwrap()
    }
    #[test]
    fn binding_survives_recovery_without_relaunch_or_adoption() {
        let (root, mut scheduler) = fixture(1);
        let number = submit(&mut scheduler, 50);
        let job = scheduler.claim_next().unwrap().unwrap();
        scheduler.bind_session(number, id(1), &job.context).unwrap();
        let bytes = fs::read(root.path().join("scheduler/sessions.json")).unwrap();
        scheduler.bind_session(number, id(1), &job.context).unwrap();
        assert_eq!(
            fs::read(root.path().join("scheduler/sessions.json")).unwrap(),
            bytes
        );
        assert!(scheduler.bind_session(number, id(2), &job.context).is_err());
        drop(scheduler);
        let mut reopened =
            crate::scheduler::Scheduler::open(&root.path().join("scheduler")).unwrap();
        assert_eq!(
            reopened.session_binding(number).unwrap().unwrap().session,
            id(1)
        );
        assert_eq!(
            reopened.snapshot().unwrap().jobs[&number].state,
            JobState::Interrupted
        );
        assert!(reopened.claim_next().is_err());
        reopened.acknowledge_interrupted(number).unwrap();
        assert!(reopened.claim_next().unwrap().is_none());
        assert_eq!(
            fs::read(root.path().join("scheduler/sessions.json")).unwrap(),
            bytes
        );
    }
    #[test]
    fn no_claim_context_forgery_duplicate_session_or_job_isolation() {
        let (root, mut scheduler) = fixture(2);
        let n = submit(&mut scheduler, 50);
        assert!(
            scheduler
                .bind_session(
                    n,
                    id(1),
                    &scheduler.snapshot().unwrap().jobs[&n].context.clone()
                )
                .is_err()
        );
        assert!(!root.path().join("scheduler/sessions.json").exists());
        let first = scheduler.claim_next().unwrap().unwrap();
        let second_number = submit(&mut scheduler, 50);
        let second = scheduler.claim_next().unwrap().unwrap();
        let mut forged = first.context.clone();
        forged.uid += 1;
        assert!(scheduler.bind_session(n, id(1), &forged).is_err());
        scheduler.bind_session(n, id(1), &first.context).unwrap();
        assert!(
            scheduler
                .bind_session(second_number, id(1), &second.context)
                .is_err()
        );
        scheduler
            .bind_session(second_number, id(2), &second.context)
            .unwrap();
        assert_ne!(
            scheduler.session_binding(n).unwrap(),
            scheduler.session_binding(second_number).unwrap()
        );
        assert!(scheduler.session_binding(u64::MAX).unwrap().is_none());
    }
    #[test]
    fn uncertain_publish_poison_blocks_every_operation_until_explicit_reopen() {
        let (root, mut scheduler) = fixture(1);
        let n = submit(&mut scheduler, 50);
        let job = scheduler.claim_next().unwrap().unwrap();
        let error = scheduler.sessions.bind_with(
            &scheduler.state,
            n,
            id(1),
            &job.context,
            |path, bytes| {
                crate::persistence::atomic_write(path, bytes, 0o600)?;
                Err(io::Error::other("injected after durable replace"))
            },
        );
        assert!(error.is_err());
        assert!(scheduler.snapshot().is_err());
        assert!(scheduler.claim_next().is_err());
        assert!(scheduler.session_binding(n).is_err());
        assert!(scheduler.bind_session(n, id(1), &job.context).is_err());
        drop(scheduler);
        let reopened = crate::scheduler::Scheduler::open(&root.path().join("scheduler")).unwrap();
        assert_eq!(
            reopened.snapshot().unwrap().jobs[&n].state,
            JobState::Interrupted
        );
        assert_eq!(reopened.session_binding(n).unwrap().unwrap().session, id(1));
    }
    #[test]
    fn corrupt_duplicate_or_foreign_catalog_bindings_never_repaired() {
        let (root, mut scheduler) = fixture(1);
        let n = submit(&mut scheduler, 50);
        let job = scheduler.claim_next().unwrap().unwrap();
        scheduler.bind_session(n, id(1), &job.context).unwrap();
        drop(scheduler);
        let path = root.path().join("scheduler/sessions.json");
        let bytes = fs::read(&path).unwrap();
        let mut record: Record = serde_json::from_slice(&bytes).unwrap();
        record.bindings.push(record.bindings[0].clone());
        let duplicate = serde_json::to_vec(&record).unwrap();
        fs::write(&path, &duplicate).unwrap();
        assert!(crate::scheduler::Scheduler::open(&root.path().join("scheduler")).is_err());
        assert_eq!(fs::read(&path).unwrap(), duplicate);
        fs::write(&path, &bytes).unwrap();
        let (other, other_store) = fixture(1);
        drop(other_store);
        fs::write(other.path().join("scheduler/sessions.json"), &bytes).unwrap();
        assert!(crate::scheduler::Scheduler::open(&other.path().join("scheduler")).is_err());
        fs::write(&path, b"{}").unwrap();
        assert!(crate::scheduler::Scheduler::open(&root.path().join("scheduler")).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"{}");
    }
    #[test]
    fn private_files_no_aliases_and_legacy_absence_stays_unknown() {
        use std::os::unix::fs::PermissionsExt;
        let (root, mut scheduler) = fixture(1);
        let n = submit(&mut scheduler, 50);
        assert!(scheduler.session_binding(n).unwrap().is_none());
        assert!(!root.path().join("scheduler/sessions.json").exists());
        let job = scheduler.claim_next().unwrap().unwrap();
        scheduler.bind_session(n, id(1), &job.context).unwrap();
        let path = root.path().join("scheduler/sessions.json");
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
        drop(scheduler);
        fs::hard_link(&path, root.path().join("scheduler/alias")).unwrap();
        assert!(crate::scheduler::Scheduler::open(&root.path().join("scheduler")).is_err());
        fs::remove_file(root.path().join("scheduler/alias")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(crate::scheduler::Scheduler::open(&root.path().join("scheduler")).is_err());
        for value in [
            "../session",
            "00000000000000000000000000000000",
            "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
            "123",
        ] {
            assert!(SessionId::try_from(value.to_string()).is_err());
        }
    }
    #[test]
    fn database_context_is_immutable_recovered_and_legacy_stays_unknown() {
        for database in [false, true] {
            let (root, mut scheduler) = fixture(1);
            let n = submit(&mut scheduler, 50);
            let job = scheduler.claim_next().unwrap().unwrap();
            scheduler
                .bind_session_database(n, id(1), &job.context, database)
                .unwrap();
            assert_eq!(
                scheduler
                    .session_binding(n)
                    .unwrap()
                    .unwrap()
                    .database_context,
                Some(database)
            );
            assert!(
                scheduler
                    .bind_session_database(n, id(1), &job.context, !database)
                    .is_err()
            );
            drop(scheduler);
            let path = root.path().join("scheduler/sessions.json");
            let bytes = fs::read(&path).unwrap();
            let mut record: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            record["version"] = 1.into();
            fs::write(&path, serde_json::to_vec(&record).unwrap()).unwrap();
            let legacy_smuggle = fs::read(&path).unwrap();
            assert!(crate::scheduler::Scheduler::open(&root.path().join("scheduler")).is_err());
            assert_eq!(fs::read(&path).unwrap(), legacy_smuggle);
            fs::write(&path, &bytes).unwrap();
            let reopened =
                crate::scheduler::Scheduler::open(&root.path().join("scheduler")).unwrap();
            assert_eq!(
                reopened
                    .session_binding(n)
                    .unwrap()
                    .unwrap()
                    .database_context,
                Some(database)
            );
            drop(reopened);
            record["bindings"][0]
                .as_object_mut()
                .unwrap()
                .remove("database_context");
            fs::write(&path, serde_json::to_vec(&record).unwrap()).unwrap();
            let reopened =
                crate::scheduler::Scheduler::open(&root.path().join("scheduler")).unwrap();
            assert_eq!(
                reopened
                    .session_binding(n)
                    .unwrap()
                    .unwrap()
                    .database_context,
                None
            );
        }
    }
}
