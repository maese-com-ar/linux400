//! Conservative destruction preflight; never treat missing/corrupt state as empty.
use super::*;
impl Store {
    pub(crate) fn has_queue_references(&mut self, queue_id: &str) -> io::Result<bool> {
        self.ready()?;
        token(queue_id)?;
        let result = self.persisted_queue_references(queue_id);
        if result.is_err() {
            self.poisoned = true;
        }
        result
    }
    fn persisted_queue_references(&self, queue_id: &str) -> io::Result<bool> {
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(self.directory.join("state.json"))?;
        let m = file.metadata()?;
        if !m.is_file()
            || m.nlink() != 1
            || m.uid() != unsafe { libc::geteuid() }
            || m.mode() & 0o077 != 0
            || m.len() > MAX_BYTES
        {
            return Err(invalid(
                "Unsafe message snapshot; queue removal unavailable",
            ));
        }
        let bytes = crate::persistence::read_bounded(file, MAX_BYTES)?;
        let persisted = decode_snapshot(&bytes)?;
        if serde_json::to_vec(&persisted).map_err(invalid)?
            != serde_json::to_vec(&self.state).map_err(invalid)?
        {
            return Err(invalid(
                "Message snapshot changed outside open store; no queue removal",
            ));
        }
        Ok(self.state.inquiries.iter().any(|m| m.queue_id == queue_id)
            || self.state.retired.iter().any(|m| m.queue_id == queue_id)
            || self.state.retention.iter().any(|m| m.queue_id == queue_id))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};
    fn actor() -> Actor {
        Actor {
            uid: 1001,
            profile: "USER1001".into(),
            job: "fixture".into(),
        }
    }
    #[test]
    fn live_attended_retired_and_batch_history_remain_references() {
        let r = tempfile::tempdir().unwrap();
        let mut s = Store::open(&r.path().join("messages")).unwrap();
        assert!(!s.has_queue_references("unused").unwrap());
        let n = s
            .send_typed("queue", actor(), "send", "private", Kind::Informational)
            .unwrap()
            .number;
        assert!(s.has_queue_references("queue").unwrap());
        s.acknowledge("queue", n, actor(), "ack").unwrap();
        assert!(s.has_queue_references("queue").unwrap());
        let p = s
            .plan_retention("queue", 0, &actor(), &BTreeSet::new())
            .unwrap();
        s.apply_retention("queue", 0, actor(), "batch", &p.digest, &BTreeSet::new())
            .unwrap();
        assert!(s.queue("queue").unwrap().is_empty());
        assert!(s.has_queue_references("queue").unwrap());
        assert!(!s.has_queue_references("other").unwrap());
        drop(s);
        let mut s = Store::open(&r.path().join("messages")).unwrap();
        assert!(s.has_queue_references("queue").unwrap());
    }
    #[test]
    fn unknown_persistence_is_not_empty_and_preflight_never_repairs_it() {
        let r = tempfile::tempdir().unwrap();
        let mut s = Store::open(&r.path().join("messages")).unwrap();
        let path = r.path().join("messages/state.json");
        let original = fs::read(&path).unwrap();
        for bad in 0..5 {
            match bad {
                0 => {
                    fs::write(&path, b"corrupt").unwrap();
                }
                1 => {
                    let mut changed = s.state.clone();
                    changed.next_number += 1;
                    fs::write(&path, serde_json::to_vec(&changed).unwrap()).unwrap();
                }
                2 => {
                    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
                }
                3 => {
                    fs::rename(&path, r.path().join("saved")).unwrap();
                }
                _ => {
                    fs::rename(&path, r.path().join("saved")).unwrap();
                    symlink(r.path().join("saved"), &path).unwrap();
                }
            }
            assert!(s.has_queue_references("unused").is_err());
            assert!(
                s.send_typed(
                    "unused",
                    actor(),
                    "blocked",
                    "no overwrite",
                    Kind::Informational
                )
                .is_err()
            );
            if bad == 2 {
                assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o644);
            }
            if bad == 4 {
                fs::remove_file(&path).unwrap();
            }
            if bad >= 3 {
                fs::rename(r.path().join("saved"), &path).unwrap();
            }
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
            fs::write(&path, &original).unwrap();
            assert!(s.has_queue_references("unused").is_err());
            drop(s);
            s = Store::open(&r.path().join("messages")).unwrap();
            assert!(!s.has_queue_references("unused").unwrap());
        }
        assert!(
            s.install_with(s.state.clone(), |_, _| Err(io::Error::other(
                "synthetic uncertainty"
            )))
            .is_err()
        );
        assert!(s.has_queue_references("unused").is_err());
    }
}
