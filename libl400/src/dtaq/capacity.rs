//! Optional live-entry cap, derived under the existing shared queue lock.
use super::*;
pub(super) const ATTRIBUTE: &str = "user.l400.dtaq.maxentries";
pub(super) const MAXIMUM: usize = 4096;

pub(super) fn validate(value: Option<usize>) -> Result<(), DtaqError> {
    if value.is_some_and(|n| !(1..=MAXIMUM).contains(&n)) {
        return Err(DtaqError::InvalidType(
            "CRTDTAQ MAXENTRIES must be 1..4096".into(),
        ));
    }
    Ok(())
}
pub(super) fn decode(raw: Option<&[u8]>) -> Result<Option<usize>, DtaqError> {
    let Some(raw) = raw else { return Ok(None) };
    let text = std::str::from_utf8(raw)
        .map_err(|_| DtaqError::InvalidType("Invalid DTAQ MAXENTRIES metadata".into()))?;
    let n = text
        .parse::<usize>()
        .map_err(|_| DtaqError::InvalidType("Invalid DTAQ MAXENTRIES metadata".into()))?;
    validate(Some(n))?;
    if text != n.to_string() {
        return Err(DtaqError::InvalidType(
            "Noncanonical DTAQ MAXENTRIES; no repair".into(),
        ));
    }
    Ok(Some(n))
}
pub(super) fn read(path: &Path) -> Result<Option<usize>, DtaqError> {
    let raw = xattr::get(path, ATTRIBUTE).map_err(ObjectError::from)?;
    decode(raw.as_deref())
}
impl DataQueue {
    pub fn maximum_entries(&self) -> Result<Option<usize>, DtaqError> {
        let _guard = self.queue_guard()?;
        Ok(self.entry_capacity)
    }
    pub(super) fn check_capacity_definition(&self) -> Result<(), DtaqError> {
        if read(&self.path)? != self.entry_capacity {
            return Err(DtaqError::InvalidType(
                "DTAQ MAXENTRIES changed; no implicit migration".into(),
            ));
        }
        Ok(())
    }
    /// Caller holds queue_guard. Scan at most configured maximum plus one;
    /// no persistent counter can drift from an actual committed tree entry.
    pub(super) fn capacity_count(&self) -> Result<Option<usize>, DtaqError> {
        Ok(self.capacity_usage()?.map(|(count, _)| count))
    }
    fn capacity_usage(&self) -> Result<Option<(usize, usize)>, DtaqError> {
        let Some(maximum) = self.entry_capacity else {
            return Ok(None);
        };
        let DataQueueStorage::Sled { tree, .. } = &self.storage else {
            return Err(DtaqError::InvalidType(
                "Configured capacity requires sled".into(),
            ));
        };
        let mut count = 0;
        let mut payload_bytes = 0usize;
        for row in tree.iter().take(maximum + 1) {
            let (_, value) = row?;
            count += 1;
            if self.byte_capacity.is_some() {
                payload_bytes = payload_bytes
                    .checked_add(value.len())
                    .ok_or_else(|| DtaqError::InvalidType("DTAQ byte count overflow".into()))?;
                if self.byte_capacity.is_some_and(|n| payload_bytes > n) {
                    return Err(DtaqError::InvalidType(
                        "DTAQ exceeds configured MAXBYTES; no automatic repair".into(),
                    ));
                }
            }
        }
        if count > maximum {
            return Err(DtaqError::InvalidType(
                "DTAQ exceeds configured MAXENTRIES; no automatic repair".into(),
            ));
        }
        Ok(Some((count, payload_bytes)))
    }
    pub(super) fn require_entry_space(&self, added_bytes: usize) -> Result<(), DtaqError> {
        if let Some((count, bytes)) = self.capacity_usage()? {
            if Some(count) == self.entry_capacity {
                return Err(DtaqError::Full);
            }
            if self
                .byte_capacity
                .is_some_and(|n| added_bytes > n.saturating_sub(bytes))
            {
                return Err(DtaqError::ByteFull);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    fn fixture(maximum: usize, keyed: bool) -> (tempfile::TempDir, DataQueue) {
        let root = tempfile::tempdir().unwrap();
        let lib = crate::object::create_library(root.path(), "QGPL").unwrap();
        let q = crtdtaq_with_capacity(&lib, "Q", keyed.then_some(1), Some(4), maximum).unwrap();
        (root, q)
    }
    #[test]
    fn boundaries_invalid_creation_and_count_only_do_not_adopt_legacy() {
        let root = tempfile::tempdir().unwrap();
        let lib = crate::object::create_library(root.path(), "QGPL").unwrap();
        for n in [0, MAXIMUM + 1, usize::MAX] {
            assert!(crtdtaq_with_capacity(&lib, "BAD", None, None, n).is_err());
            assert!(!lib.join("BAD").exists());
        }
        for raw in [
            b"".as_slice(),
            b"0",
            b"4097",
            b"02",
            b"+2",
            b" 2",
            b"2 ",
            b"-1",
            b"\xff",
        ] {
            assert!(decode(Some(raw)).is_err());
        }
        let q = crtdtaq_with_capacity(&lib, "MAX", None, None, MAXIMUM).unwrap();
        assert_eq!(q.maximum_entries().unwrap(), Some(MAXIMUM));
        q.snddtaq(b"12345").unwrap();
        assert_eq!(q.maximum_entry_length().unwrap(), None);
        let q = crtdtaq(&lib, "OLD").unwrap();
        for _ in 0..3 {
            q.snddtaq(b"12345").unwrap();
        }
        assert_eq!(q.read_all().unwrap().len(), 3);
        assert_eq!(q.maximum_entries().unwrap(), None);
        assert!(xattr::get(lib.join("OLD"), ATTRIBUTE).unwrap().is_none());
    }
    #[test]
    fn fifo_full_empty_payload_and_failed_receive_preserve_slots_allocator_and_health() {
        let (root, q) = fixture(2, false);
        q.snddtaq(b"").unwrap();
        q.snddtaq(b"1234").unwrap();
        let ids = q.read_all().unwrap();
        for _ in 0..3 {
            assert!(matches!(q.snddtaq(b"x"), Err(DtaqError::Full)));
        }
        assert_eq!(q.read_all().unwrap(), ids);
        assert!(!*q.health.lock().unwrap());
        assert!(q.receive_fifo_bounded(0).unwrap().data.is_empty());
        q.snddtaq(b"next").unwrap();
        assert_eq!(q.read_all().unwrap()[1].0, ids[1].0 + 1);
        assert!(matches!(
            q.receive_fifo_bounded(3),
            Err(DtaqError::ReceiveLimit)
        ));
        assert!(matches!(q.snddtaq(b"x"), Err(DtaqError::Full)));
        assert_eq!(q.rcvdtaq(0).unwrap(), b"1234");
        q.snddtaq(b"ok").unwrap();
        drop(q);
        let q = DataQueue::open(&root.path().join("QGPL/Q")).unwrap();
        assert_eq!(q.maximum_entries().unwrap(), Some(2));
        assert!(matches!(q.snddtaq(b"x"), Err(DtaqError::Full)));
    }
    #[test]
    fn keyed_cap_is_global_across_keys_peek_and_failed_buffer_do_not_release() {
        let (_root, q) = fixture(3, true);
        for (key, value) in [(b"A", b"1234".as_slice()), (b"B", b"b"), (b"A", b"a")] {
            q.send_keyed(key, value).unwrap();
        }
        assert!(matches!(q.send_keyed(b"C", b"c"), Err(DtaqError::Full)));
        assert_eq!(
            q.receive_keyed_bounded(b"A", KeyOrder::Eq, 4, true)
                .unwrap()
                .data,
            b"1234"
        );
        assert!(matches!(
            q.receive_keyed_bounded(b"A", KeyOrder::Eq, 3, false),
            Err(DtaqError::ReceiveLimit)
        ));
        assert!(matches!(
            q.receive_keyed_eq(b"C", 0, false),
            Err(DtaqError::Empty)
        ));
        assert!(matches!(q.send_keyed(b"C", b"c"), Err(DtaqError::Full)));
        assert_eq!(q.receive_keyed_eq(b"A", 0, false).unwrap(), b"1234");
        q.send_keyed(b"C", b"c").unwrap();
        assert_eq!(q.receive_keyed_eq(b"B", 0, false).unwrap(), b"b");
        assert_eq!(q.receive_keyed_eq(b"A", 0, false).unwrap(), b"a");
        assert_eq!(q.receive_keyed_eq(b"C", 0, false).unwrap(), b"c");
    }
    #[test]
    fn cached_definition_never_adopts_drift_removal_or_corruption() {
        let (root, q) = fixture(2, false);
        let path = root.path().join("QGPL/Q");
        q.snddtaq(b"kept").unwrap();
        for raw in [b"1".as_slice(), b"02", b"4097"] {
            xattr::set(&path, ATTRIBUTE, raw).unwrap();
            assert!(q.read_all().is_err());
            assert!(q.rcvdtaq(0).is_err());
            assert!(q.snddtaq(b"x").is_err());
            assert_eq!(xattr::get(&path, ATTRIBUTE).unwrap().unwrap(), raw);
        }
        xattr::remove(&path, ATTRIBUTE).unwrap();
        assert!(q.read_all().is_err());
        xattr::set(&path, ATTRIBUTE, b"2").unwrap();
        assert_eq!(q.rcvdtaq(0).unwrap(), b"kept");
    }
    #[test]
    fn corrupt_overfull_tree_refuses_without_consumption_or_implicit_repair() {
        let (_root, q) = fixture(2, false);
        q.snddtaq(b"a").unwrap();
        q.snddtaq(b"b").unwrap();
        let DataQueueStorage::Sled { tree, .. } = &q.storage else {
            unreachable!()
        };
        tree.insert(999u64.to_be_bytes(), b"bad").unwrap();
        assert!(q.read_all().is_err());
        assert!(q.rcvdtaq(0).is_err());
        assert!(q.snddtaq(b"x").is_err());
        assert!(q.maximum_entries().is_err());
        assert_eq!(tree.len().unwrap(), 3);
        assert!(!*q.health.lock().unwrap());
    }
    #[test]
    fn concurrent_handles_never_oversubscribe_and_full_rejections_do_not_allocate() {
        let (root, q) = fixture(7, false);
        let other = DataQueue::open(&root.path().join("QGPL/Q")).unwrap();
        let handles = [Arc::new(q), Arc::new(other)];
        let mut workers = vec![];
        for n in 0..8 {
            let q = handles[n % 2].clone();
            workers.push(std::thread::spawn(move || {
                let mut accepted = 0;
                for i in 0..20 {
                    match q.snddtaq(&[n as u8, i]) {
                        Ok(()) => accepted += 1,
                        Err(DtaqError::Full) => (),
                        error => panic!("{error:?}"),
                    }
                }
                accepted
            }));
        }
        let accepted: usize = workers.into_iter().map(|t| t.join().unwrap()).sum();
        let rows = handles[0].read_all().unwrap();
        assert_eq!(accepted, 7);
        assert_eq!(rows.len(), 7);
        assert!(rows.windows(2).all(|r| r[1].0 == r[0].0 + 1));
        handles[0].rcvdtaq(0).unwrap();
        handles[1].snddtaq(b"next").unwrap();
        assert_eq!(
            handles[0].read_all().unwrap().last().unwrap().0,
            rows.last().unwrap().0 + 1
        );
    }
}
