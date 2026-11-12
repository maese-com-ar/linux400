//! Optional aggregate live-payload byte budget, paired with bounded entry count.
use super::*;
pub(super) const ATTRIBUTE: &str = "user.l400.dtaq.maxbytes";
pub(super) const MAXIMUM: usize = 8 * 1024 * 1024;
pub(super) fn validate(value: Option<usize>, entries: Option<usize>) -> Result<(), DtaqError> {
    if value.is_some_and(|n| !(1..=MAXIMUM).contains(&n)) {
        return Err(DtaqError::InvalidType(
            "CRTDTAQ MAXBYTES must be 1..8388608".into(),
        ));
    }
    if value.is_some() && entries.is_none() {
        return Err(DtaqError::InvalidType(
            "MAXBYTES requires explicit MAXENTRIES; no default adopted".into(),
        ));
    }
    Ok(())
}
pub(super) fn decode(
    raw: Option<&[u8]>,
    entries: Option<usize>,
) -> Result<Option<usize>, DtaqError> {
    let Some(raw) = raw else { return Ok(None) };
    let text = std::str::from_utf8(raw)
        .map_err(|_| DtaqError::InvalidType("Invalid MAXBYTES metadata".into()))?;
    let n = text
        .parse::<usize>()
        .map_err(|_| DtaqError::InvalidType("Invalid MAXBYTES metadata".into()))?;
    validate(Some(n), entries)?;
    if text != n.to_string() {
        return Err(DtaqError::InvalidType(
            "Noncanonical MAXBYTES metadata; no repair".into(),
        ));
    }
    Ok(Some(n))
}
pub(super) fn read(path: &Path, entries: Option<usize>) -> Result<Option<usize>, DtaqError> {
    let raw = xattr::get(path, ATTRIBUTE).map_err(ObjectError::from)?;
    decode(raw.as_deref(), entries)
}
impl DataQueue {
    pub fn maximum_bytes(&self) -> Result<Option<usize>, DtaqError> {
        let _guard = self.queue_guard()?;
        Ok(self.byte_capacity)
    }
    pub(super) fn check_byte_capacity_definition(&self) -> Result<(), DtaqError> {
        if read(&self.path, self.entry_capacity)? != self.byte_capacity {
            return Err(DtaqError::InvalidType(
                "DTAQ MAXBYTES changed; no implicit migration".into(),
            ));
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    fn fixture(keyed: bool) -> (tempfile::TempDir, DataQueue) {
        let root = tempfile::tempdir().unwrap();
        let lib = crate::object::create_library(root.path(), "QGPL").unwrap();
        let q = crtdtaq_with_byte_capacity(&lib, "Q", keyed.then_some(1), Some(4), 4, 5).unwrap();
        (root, q)
    }
    #[test]
    fn invalid_inputs_pairing_and_legacy_count_only_are_distinct() {
        let root = tempfile::tempdir().unwrap();
        let lib = crate::object::create_library(root.path(), "QGPL").unwrap();
        for n in [0, MAXIMUM + 1, usize::MAX] {
            assert!(crtdtaq_with_byte_capacity(&lib, "BAD", None, None, 4, n).is_err());
            assert!(!lib.join("BAD").exists());
        }
        for raw in [
            b"".as_slice(),
            b"0",
            b"8388609",
            b"05",
            b"+5",
            b" 5",
            b"5 ",
            b"\xff",
        ] {
            assert!(decode(Some(raw), Some(4)).is_err());
        }
        assert!(decode(Some(b"5"), None).is_err());
        assert_eq!(decode(None, None).unwrap(), None);
        let max = crtdtaq_with_byte_capacity(&lib, "MAX", None, None, 4096, MAXIMUM).unwrap();
        assert_eq!(max.maximum_bytes().unwrap(), Some(MAXIMUM));
        max.snddtaq(&vec![0; MAXIMUM]).unwrap();
        assert!(matches!(max.snddtaq(b"x"), Err(DtaqError::ByteFull)));
        assert_eq!(max.rcvdtaq(0).unwrap().len(), MAXIMUM);
        let old = crtdtaq_with_capacity(&lib, "OLD", None, None, 3).unwrap();
        for _ in 0..3 {
            old.snddtaq(b"12345").unwrap();
        }
        assert_eq!(old.read_all().unwrap().len(), 3);
        assert_eq!(old.maximum_bytes().unwrap(), None);
        assert!(xattr::get(lib.join("OLD"), ATTRIBUTE).unwrap().is_none());
    }
    #[test]
    fn fifo_exact_bytes_empty_entries_and_failed_receives_preserve_budget_and_ids() {
        let (_root, q) = fixture(false);
        q.snddtaq(b"1234").unwrap();
        q.snddtaq(b"").unwrap();
        let id = q.read_all().unwrap()[0].0;
        assert!(matches!(q.snddtaq(b"12"), Err(DtaqError::ByteFull)));
        assert!(matches!(
            q.receive_fifo_bounded(3),
            Err(DtaqError::ReceiveLimit)
        ));
        assert!(matches!(q.snddtaq(b"12"), Err(DtaqError::ByteFull)));
        q.snddtaq(b"5").unwrap();
        q.snddtaq(b"").unwrap();
        let rows = q.read_all().unwrap();
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[2].0, id + 2);
        assert_eq!(rows[3].0, id + 3);
        assert!(matches!(q.snddtaq(b""), Err(DtaqError::Full)));
        assert!(!*q.health.lock().unwrap());
        assert_eq!(q.rcvdtaq(0).unwrap(), b"1234");
        q.snddtaq(b"next").unwrap();
        assert_eq!(
            q.read_all()
                .unwrap()
                .iter()
                .map(|r| r.1.len())
                .sum::<usize>(),
            5
        );
    }
    #[test]
    fn keyed_budget_is_shared_payload_only_and_peek_does_not_release() {
        let (_root, q) = fixture(true);
        q.send_keyed(b"A", b"1234").unwrap();
        q.send_keyed(b"B", b"5").unwrap();
        assert!(matches!(q.send_keyed(b"C", b"x"), Err(DtaqError::ByteFull)));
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
        assert!(matches!(q.send_keyed(b"C", b"x"), Err(DtaqError::ByteFull)));
        assert_eq!(q.receive_keyed_eq(b"A", 0, false).unwrap(), b"1234");
        q.send_keyed(b"C", b"xyz").unwrap();
        assert_eq!(q.receive_keyed_eq(b"B", 0, false).unwrap(), b"5");
        assert_eq!(q.receive_keyed_eq(b"C", 0, false).unwrap(), b"xyz");
    }
    #[test]
    fn definition_drift_corruption_or_missing_count_is_not_adopted() {
        let (root, q) = fixture(false);
        let path = root.path().join("QGPL/Q");
        q.snddtaq(b"kept").unwrap();
        for raw in [b"4".as_slice(), b"05", b"8388609"] {
            xattr::set(&path, ATTRIBUTE, raw).unwrap();
            assert!(q.read_all().is_err());
            assert!(q.snddtaq(b"x").is_err());
            assert!(q.rcvdtaq(0).is_err());
            assert_eq!(xattr::get(&path, ATTRIBUTE).unwrap().unwrap(), raw);
        }
        xattr::remove(&path, ATTRIBUTE).unwrap();
        assert!(q.read_all().is_err());
        xattr::set(&path, ATTRIBUTE, b"5").unwrap();
        xattr::remove(&path, capacity::ATTRIBUTE).unwrap();
        assert!(DataQueue::open(&path).is_err());
        xattr::set(&path, capacity::ATTRIBUTE, b"4").unwrap();
        assert_eq!(q.rcvdtaq(0).unwrap(), b"kept");
    }
    #[test]
    fn persisted_overbudget_payloads_refuse_without_implicit_drain_or_repair() {
        let (_root, q) = fixture(false);
        q.snddtaq(b"1234").unwrap();
        let DataQueueStorage::Sled { tree, .. } = &q.storage else {
            unreachable!()
        };
        tree.insert(999u64.to_be_bytes(), b"xx").unwrap();
        assert!(q.maximum_bytes().is_err());
        assert!(q.read_all().is_err());
        assert!(q.rcvdtaq(0).is_err());
        assert!(q.snddtaq(b"x").is_err());
        assert_eq!(tree.len().unwrap(), 2);
        assert!(!*q.health.lock().unwrap());
    }
    #[test]
    fn concurrent_producers_never_oversubscribe_bytes_or_allocate_rejected_ids() {
        let root = tempfile::tempdir().unwrap();
        let lib = crate::object::create_library(root.path(), "QGPL").unwrap();
        let q = Arc::new(crtdtaq_with_byte_capacity(&lib, "Q", None, Some(4), 32, 10).unwrap());
        let mut workers = vec![];
        for n in 0..8 {
            let q = q.clone();
            workers.push(std::thread::spawn(move || {
                let mut accepted = 0;
                for i in 0..20 {
                    match q.snddtaq(&[n, i]) {
                        Ok(()) => accepted += 1,
                        Err(DtaqError::ByteFull) => (),
                        error => panic!("{error:?}"),
                    }
                }
                accepted
            }));
        }
        assert_eq!(
            workers
                .into_iter()
                .map(|t| t.join().unwrap())
                .sum::<usize>(),
            5
        );
        let rows = q.read_all().unwrap();
        assert_eq!(rows.iter().map(|r| r.1.len()).sum::<usize>(), 10);
        assert!(rows.windows(2).all(|r| r[1].0 == r[0].0 + 1));
        q.rcvdtaq(0).unwrap();
        q.snddtaq(b"ok").unwrap();
        assert_eq!(
            q.read_all().unwrap().last().unwrap().0,
            rows.last().unwrap().0 + 1
        );
    }
}
