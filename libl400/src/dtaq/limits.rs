//! Optional immutable per-entry bound; legacy queues are never adopted.
use super::*;
pub(super) const ATTRIBUTE: &str = "user.l400.dtaq.maxlen";

pub(super) fn validate(maximum: Option<usize>) -> Result<(), DtaqError> {
    if maximum.is_some_and(|n| !(1..=64512).contains(&n)) {
        return Err(DtaqError::InvalidType(
            "CRTDTAQ MAXLEN must be 1..64512 bytes".into(),
        ));
    }
    Ok(())
}
pub(super) fn decode(raw: Option<&[u8]>) -> Result<Option<usize>, DtaqError> {
    let Some(raw) = raw else { return Ok(None) };
    let text = std::str::from_utf8(raw)
        .map_err(|_| DtaqError::InvalidType("Invalid DTAQ MAXLEN metadata".into()))?;
    let n = text
        .parse::<usize>()
        .map_err(|_| DtaqError::InvalidType("Invalid DTAQ MAXLEN metadata".into()))?;
    validate(Some(n))?;
    if text != n.to_string() {
        return Err(DtaqError::InvalidType(
            "Noncanonical DTAQ MAXLEN metadata; no repair".into(),
        ));
    }
    Ok(Some(n))
}
pub(super) fn read(path: &Path) -> Result<Option<usize>, DtaqError> {
    let raw = xattr::get(path, ATTRIBUTE).map_err(ObjectError::from)?;
    decode(raw.as_deref())
}
impl DataQueue {
    pub fn maximum_entry_length(&self) -> Result<Option<usize>, DtaqError> {
        let _guard = self.queue_guard()?;
        Ok(self.entry_maximum)
    }
    pub(super) fn check_entry_definition(&self) -> Result<(), DtaqError> {
        if read(&self.path)? != self.entry_maximum {
            return Err(DtaqError::InvalidType(
                "DTAQ MAXLEN definition changed; close and review, no implicit migration".into(),
            ));
        }
        Ok(())
    }
    pub(super) fn check_entry_length(&self, length: usize) -> Result<(), DtaqError> {
        if self.entry_maximum.is_some_and(|maximum| length > maximum) {
            return Err(DtaqError::EntryLength);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    #[test]
    fn explicit_boundaries_and_legacy_remain_distinct_without_creation_on_invalid_input() {
        let root = tempfile::tempdir().unwrap();
        let lib = crate::object::create_library(root.path(), "QGPL").unwrap();
        for n in [0, 64513, usize::MAX] {
            assert!(crtdtaq_bounded(&lib, "BAD", None, n).is_err());
            assert!(!lib.join("BAD").exists());
        }
        for raw in [
            b"".as_slice(),
            b"0",
            b"64513",
            b"04",
            b"+4",
            b" 4",
            b"4 ",
            b"-1",
            b"\xff",
        ] {
            assert!(decode(Some(raw)).is_err());
        }
        assert_eq!(decode(None).unwrap(), None);
        let q = crtdtaq(&lib, "OLD").unwrap();
        q.snddtaq(&vec![b'x'; 64513]).unwrap();
        assert_eq!(q.rcvdtaq(0).unwrap().len(), 64513);
        assert!(xattr::get(lib.join("OLD"), ATTRIBUTE).unwrap().is_none());
        let q = crtdtaq_bounded(&lib, "MAX", None, 64512).unwrap();
        q.snddtaq(&vec![0; 64512]).unwrap();
        assert!(matches!(
            q.snddtaq(&vec![0; 64513]),
            Err(DtaqError::EntryLength)
        ));
        assert_eq!(q.rcvdtaq(0).unwrap().len(), 64512);
    }
    #[test]
    fn fifo_rejection_does_not_allocate_poison_or_consume_and_reopen_preserves_bound() {
        let root = tempfile::tempdir().unwrap();
        let lib = crate::object::create_library(root.path(), "QGPL").unwrap();
        let q = crtdtaq_bounded(&lib, "FIFO", None, 4).unwrap();
        q.snddtaq(b"").unwrap();
        assert!(matches!(q.snddtaq(b"12345"), Err(DtaqError::EntryLength)));
        q.snddtaq(&[0, 255, 1, 2]).unwrap();
        let rows = q.read_all().unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].0, rows[0].0 + 1);
        assert!(q.rcvdtaq(0).unwrap().is_empty());
        assert_eq!(q.rcvdtaq(0).unwrap(), [0, 255, 1, 2]);
        drop(q);
        let q = DataQueue::open(&lib.join("FIFO")).unwrap();
        assert_eq!(q.maximum_entry_length().unwrap(), Some(4));
        assert!(matches!(q.snddtaq(b"12345"), Err(DtaqError::EntryLength)));
    }
    #[test]
    fn keyed_limit_is_payload_bytes_independent_of_key_and_caller_receive_limit() {
        let root = tempfile::tempdir().unwrap();
        let lib = crate::object::create_library(root.path(), "QGPL").unwrap();
        let q = crtdtaq_bounded(&lib, "KEYED", Some(256), 4).unwrap();
        let key = vec![1; 256];
        q.send_keyed(&key, b"1234").unwrap();
        assert!(matches!(
            q.send_keyed(&key, b"12345"),
            Err(DtaqError::EntryLength)
        ));
        q.send_keyed(&key, b"1").unwrap();
        let rows = q.read_keyed_eq_bounded(&key, 10, 1024).unwrap();
        assert_eq!(rows[1].0, rows[0].0 + 1);
        assert!(matches!(
            q.receive_keyed_bounded(&key, KeyOrder::Eq, 3, false),
            Err(DtaqError::ReceiveLimit)
        ));
        assert_eq!(
            q.receive_keyed_bounded(&key, KeyOrder::Eq, 4, false)
                .unwrap()
                .data,
            b"1234"
        );
        assert_eq!(q.receive_keyed_eq(&key, 0, false).unwrap(), b"1");
    }
    #[test]
    fn changed_or_corrupt_metadata_is_not_adopted_by_cached_handles() {
        let root = tempfile::tempdir().unwrap();
        let lib = crate::object::create_library(root.path(), "QGPL").unwrap();
        let q = crtdtaq_bounded(&lib, "Q", None, 4).unwrap();
        q.snddtaq(b"1234").unwrap();
        for raw in [b"3".as_slice(), b"04", b"64513"] {
            xattr::set(lib.join("Q"), ATTRIBUTE, raw).unwrap();
            assert!(q.read_all().is_err());
            assert!(q.snddtaq(b"1").is_err());
            assert!(q.rcvdtaq(0).is_err());
            assert_eq!(xattr::get(lib.join("Q"), ATTRIBUTE).unwrap().unwrap(), raw);
        }
        xattr::remove(lib.join("Q"), ATTRIBUTE).unwrap();
        assert!(q.read_all().is_err());
        xattr::set(lib.join("Q"), ATTRIBUTE, b"4").unwrap();
        assert_eq!(q.rcvdtaq(0).unwrap(), b"1234");
    }
    #[test]
    fn corrupt_persisted_oversized_entry_is_never_consumed_or_displayed() {
        let root = tempfile::tempdir().unwrap();
        let lib = crate::object::create_library(root.path(), "QGPL").unwrap();
        for key_length in [None, Some(1)] {
            let name = if key_length.is_some() { "K" } else { "F" };
            let q = crtdtaq_bounded(&lib, name, key_length, 4).unwrap();
            let DataQueueStorage::Sled { tree, .. } = &q.storage else {
                unreachable!()
            };
            let mut key = vec![b'A'; key_length.unwrap_or(0)];
            key.extend_from_slice(&9u64.to_be_bytes());
            tree.insert(&key, b"12345").unwrap();
            if key_length.is_some() {
                assert!(matches!(
                    q.receive_keyed_bounded(b"A", KeyOrder::Eq, 64512, false),
                    Err(DtaqError::EntryLength)
                ));
                assert!(q.read_keyed_eq_bounded(b"A", 10, 1024).is_err());
            } else {
                assert!(matches!(q.rcvdtaq(0), Err(DtaqError::EntryLength)));
                assert!(q.read_all().is_err());
            }
            assert_eq!(tree.get(&key).unwrap().unwrap().as_ref(), b"12345");
        }
    }
    #[test]
    fn concurrent_producers_keep_definite_rejections_out_of_the_allocator() {
        let root = tempfile::tempdir().unwrap();
        let lib = crate::object::create_library(root.path(), "QGPL").unwrap();
        let q = Arc::new(crtdtaq_bounded(&lib, "Q", None, 2).unwrap());
        let mut threads = vec![];
        for n in 0..4 {
            let q = q.clone();
            threads.push(std::thread::spawn(move || {
                for i in 0..10 {
                    assert!(matches!(q.snddtaq(b"bad"), Err(DtaqError::EntryLength)));
                    q.snddtaq(&[n, i]).unwrap();
                }
            }));
        }
        for t in threads {
            t.join().unwrap();
        }
        let rows = q.read_all().unwrap();
        assert_eq!(rows.len(), 40);
        assert!(rows.windows(2).all(|r| r[1].0 == r[0].0 + 1));
    }
}
