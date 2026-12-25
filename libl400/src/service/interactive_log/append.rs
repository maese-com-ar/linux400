//! Bounded append acceleration. Reuse decoded data only for bytes that this
//! manager has validated and durably published. The files, including every
//! immutable page, must still match before we append. Reads and reopen always
//! use the full decoder. Losing this state has no effect on the disk format.
use super::*;
use std::collections::VecDeque;

const MAX_JOBS: usize = 32;
const MAX_SERIALIZED: usize = 16 * 1024 * 1024;
const MAX_OPEN: usize = 64;

pub(super) type Pending = BTreeMap<u64, (String, usize)>;

impl Event {
    pub(super) fn accept(&self, sequence: u64, pending: &mut Pending) -> io::Result<()> {
        if self.sequence != sequence
            || !label(&self.command)
            || self.depth > 32
            || self.reference == Some(0)
        {
            return Err(invalid("Invalid interactive history event"));
        }
        if let Some(code) = &self.code {
            let (command, depth) = pending
                .remove(&self.request)
                .ok_or_else(|| invalid("Orphan interactive result"))?;
            if !label(code) || self.command != command || self.depth != depth {
                return Err(invalid("Interactive result differs from intent"));
            }
        } else if self.request != sequence
            || self.reference.is_some()
            || pending
                .insert(sequence, (self.command.clone(), self.depth))
                .is_some()
        {
            return Err(invalid("Invalid interactive intent"));
        }
        Ok(())
    }
}

pub(super) struct Active {
    pub header: History,
    pub bytes: Vec<u8>,
    pub pages: Vec<Vec<u8>>,
    pub pending: Pending,
}

impl Active {
    fn size(&self) -> usize {
        self.bytes.capacity() + self.pages.iter().map(Vec::capacity).sum::<usize>()
    }

    fn check(&self, manager: &Manager) -> io::Result<()> {
        let id = self.header.session.as_str();
        if manager.header_bytes(id)? != self.bytes {
            return Err(invalid("Interactive history header changed"));
        }
        for (number, expected) in self.pages.iter().enumerate() {
            let path = pages::path(&manager.directory, id, number)?;
            if pages::bytes(&path)? != *expected {
                return Err(invalid("Interactive history page changed"));
            }
        }
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Recent(VecDeque<Active>);

impl Recent {
    pub(super) fn remove(&mut self, id: &str) -> Option<Active> {
        let index = self
            .0
            .iter()
            .position(|x| x.header.session.as_str() == id)?;
        self.0.remove(index)
    }

    pub(super) fn keep(&mut self, active: Active) {
        self.remove(active.header.session.as_str());
        if active.header.closure.is_some()
            || active.pending.len() > MAX_OPEN
            || active.size() > MAX_SERIALIZED
        {
            return;
        }
        self.0.push_back(active);
        while self.0.len() > MAX_JOBS
            || self.0.iter().map(Active::size).sum::<usize>() > MAX_SERIALIZED
        {
            self.0.pop_front();
        }
    }

    pub(super) fn take(&mut self, manager: &Manager, id: &str) -> io::Result<Option<Active>> {
        let Some(active) = self.0.iter().find(|x| x.header.session.as_str() == id) else {
            return Ok(None);
        };
        active.check(manager)?;
        let active = self
            .remove(id)
            .ok_or_else(|| invalid("Interactive history disappeared"))?;
        // At a page boundary use the full history and the original exclusive
        // publication path, including orphan-page checks and directory sync.
        Ok((active.header.events.len() < MAX_EVENTS).then_some(active))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(job: usize, capacity: usize) -> Active {
        Active {
            header: History {
                version: 1,
                device: 1,
                inode: 1,
                session: format!("{job:032x}").try_into().unwrap(),
                uid: 42,
                profile: "QA".into(),
                closure: None,
                events: Vec::new(),
                pages: Vec::new(),
            },
            bytes: Vec::with_capacity(capacity),
            pages: Vec::new(),
            pending: Pending::new(),
        }
    }

    #[test]
    fn recent_bounds_job_count_and_retained_bytes_and_drops_oversized_replacements() {
        let mut recent = Recent::default();
        for job in 1..=MAX_JOBS {
            recent.keep(entry(job, 1));
        }
        recent.keep(entry(1, 2));
        recent.keep(entry(MAX_JOBS + 1, 3));
        assert_eq!(recent.0.len(), MAX_JOBS);
        assert!(recent.remove(&format!("{:032x}", 2)).is_none());
        assert_eq!(recent.remove(&format!("{:032x}", 1)).unwrap().size(), 2);

        let mut large = entry(1, MAX_SERIALIZED / 2);
        large.pages.push(Vec::with_capacity(MAX_SERIALIZED / 2));
        recent.keep(large);
        assert_eq!(recent.0.len(), 1);
        recent.keep(entry(1, MAX_SERIALIZED + 1));
        assert!(recent.0.is_empty());
        let mut busy = entry(1, 1);
        for n in 1..=MAX_OPEN {
            busy.pending.insert(n as u64, ("CALL".into(), 1));
        }
        recent.keep(busy);
        let mut busy = recent.remove(&format!("{:032x}", 1)).unwrap();
        busy.pending.insert(MAX_OPEN as u64 + 1, ("CALL".into(), 1));
        recent.keep(busy);
        assert!(recent.0.is_empty());
    }
}
