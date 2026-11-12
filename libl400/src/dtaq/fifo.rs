//! Bounded binary FIFO receipt. A lost reply is uncertain; never replay a receive.
use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FifoEntry {
    pub sequence: u64,
    pub data: Vec<u8>,
}

impl DataQueue {
    fn fifo_authority(&self) -> Result<(), DtaqError> {
        self.check_lifetime()?;
        if self.key_length.is_some() {
            return Err(DtaqError::InvalidType(
                "FIFO operation requires a FIFO queue".into(),
            ));
        }
        require_queue_authority(
            self.path
                .parent()
                .ok_or_else(|| DtaqError::InvalidType("Missing library".into()))?,
            crate::auth::L400Authority::Use,
        )?;
        require_queue_authority(&self.path, crate::auth::L400Authority::Change)?;
        if crate::cancellation::requested() {
            return Err(DtaqError::Cancelled);
        }
        Ok(())
    }

    pub(super) fn send_fifo(&self, buffer: &[u8]) -> Result<(), DtaqError> {
        let mut guard = self.queue_guard()?;
        self.fifo_authority()?;
        self.check_entry_length(buffer.len())?;
        self.require_entry_space(buffer.len())?;
        // Sequence allocation, insertion and flush share the receive lock. Two
        // producers cannot insert a smaller allocated ID after a larger one.
        let effect = (|| {
            match &self.storage {
                DataQueueStorage::Sled { db, tree } => {
                    let id = db.generate_id()?;
                    tree.insert(id.to_be_bytes(), buffer)?;
                    db.flush()?;
                }
                DataQueueStorage::BerkeleyDb { db } => {
                    let id = match db.last_key()? {
                        Some(key) => decode_queue_key(&key)?.checked_add(1).ok_or_else(|| {
                            DtaqError::InvalidType("FIFO sequence exhausted".into())
                        })?,
                        None => 1,
                    };
                    db.put(&id.to_be_bytes(), buffer)?;
                }
            }
            Ok(())
        })();
        if effect.is_err() {
            *guard = true;
        }
        effect
    }

    #[cfg(test)]
    pub(crate) fn receive_with_lost_ack(&self) -> Result<FifoEntry, DtaqError> {
        self.pop_fifo(64512, true, |db, _| {
            db.flush()?;
            Err(DtaqError::InvalidType(
                "synthetic lost acknowledgement after actual flush".into(),
            ))
        })
    }

    /// Nonblocking; reject an oversized head without skipping or consuming it.
    /// Empty payload is success, while an empty queue returns `DtaqError::Empty`.
    /// Sled only. Buffer resizing must use the cached receipt, not this method.
    pub fn receive_fifo_bounded(&self, maximum: usize) -> Result<FifoEntry, DtaqError> {
        if maximum > 64512 {
            return Err(DtaqError::InvalidType("MAXLEN must be 0..64512".into()));
        }
        self.pop_fifo(maximum, true, |db, _entry| {
            db.flush()?;
            Ok(())
        })
    }

    pub(super) fn pop_fifo(
        &self,
        maximum: usize,
        binary: bool,
        flush: impl FnOnce(&Db, &FifoEntry) -> Result<(), DtaqError>,
    ) -> Result<FifoEntry, DtaqError> {
        let mut guard = self.queue_guard()?;
        self.fifo_authority()?;
        match &self.storage {
            DataQueueStorage::Sled { db, tree } => {
                let (key, data) = tree.first()?.ok_or(DtaqError::Empty)?;
                let sequence = decode_queue_key(&key)?;
                self.check_entry_length(data.len())?;
                if data.len() > maximum {
                    return Err(DtaqError::ReceiveLimit);
                }
                // Never retry after an uncertain mutation or failed flush.
                let effect = (|| {
                    let result = tree.compare_and_swap(&key, Some(&data), None as Option<&[u8]>)?;
                    if result.is_err() {
                        return Err(DtaqError::InvalidType(
                            "FIFO head changed; no receive retry".into(),
                        ));
                    }
                    let entry = FifoEntry {
                        sequence,
                        data: data.to_vec(),
                    };
                    flush(db, &entry)?;
                    Ok(entry)
                })();
                if effect.is_err() {
                    *guard = true;
                }
                effect
            }
            DataQueueStorage::BerkeleyDb { db } => {
                if binary {
                    return Err(DtaqError::InvalidType(
                        "Binary FIFO receipt requires sled; no fallback".into(),
                    ));
                }
                let effect = db.pop_first().map_err(DtaqError::from);
                if effect.is_err() {
                    *guard = true;
                }
                effect?
                    .map(|data| FifoEntry { sequence: 0, data })
                    .ok_or(DtaqError::Empty)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    fn fixture() -> (tempfile::TempDir, DataQueue) {
        let root = tempfile::tempdir().unwrap();
        let library = crate::object::create_library(root.path(), "QGPL").unwrap();
        let queue = crtdtaq(&library, "FIFO").unwrap();
        (root, queue)
    }
    #[test]
    fn empty_binary_limits_fifo_and_legacy_interoperate() {
        let (_root, queue) = fixture();
        for bytes in [
            vec![],
            vec![0, 255, 128],
            (0..=255).collect(),
            vec![0; 64512],
        ] {
            queue.snddtaq(&bytes).unwrap();
        }
        assert_eq!(queue.receive_fifo_bounded(0).unwrap().data, b"");
        assert!(queue.receive_fifo_bounded(2).is_err());
        assert!(queue.receive_fifo_bounded(64513).is_err());
        assert_eq!(queue.rcvdtaq(0).unwrap(), [0, 255, 128]);
        assert_eq!(
            queue.receive_fifo_bounded(256).unwrap().data,
            (0..=255).collect::<Vec<u8>>()
        );
        assert!(queue.receive_fifo_bounded(64511).is_err());
        assert_eq!(
            queue.receive_fifo_bounded(64512).unwrap().data,
            vec![0; 64512]
        );
        assert!(matches!(
            queue.receive_fifo_bounded(0),
            Err(DtaqError::Empty)
        ));
    }
    #[test]
    fn binary_rejects_corrupt_head_and_keyed_without_consumption() {
        let (root, queue) = fixture();
        let DataQueueStorage::Sled { tree, .. } = &queue.storage else {
            unreachable!()
        };
        tree.insert([0u8], b"bad").unwrap();
        assert!(queue.receive_fifo_bounded(3).is_err());
        assert_eq!(tree.len().unwrap(), 1);
        let keyed = crtdtaq_keyed(&root.path().join("QGPL"), "KEYED", 1).unwrap();
        keyed.send_keyed(&[1], b"kept").unwrap();
        assert!(keyed.receive_fifo_bounded(4).is_err());
        assert_eq!(keyed.receive_keyed_eq(&[1], 0, false).unwrap(), b"kept");
    }
    #[test]
    fn flush_failure_never_retries_or_reinserts_and_blocks_all_live_handles() {
        let (root, queue) = fixture();
        let other = DataQueue::open(&queue.path).unwrap();
        queue.snddtaq(b"first").unwrap();
        queue.snddtaq(b"second").unwrap();
        assert!(
            queue
                .pop_fifo(20, true, |db, _entry| {
                    db.flush()?;
                    Err(DtaqError::InvalidType(
                        "synthetic acknowledgement failure after flush".into(),
                    ))
                })
                .is_err()
        );
        assert!(other.receive_fifo_bounded(20).is_err());
        assert!(other.rcvdtaq(0).is_err());
        assert!(other.snddtaq(b"third").is_err());
        let path = queue.path.clone();
        drop(queue);
        drop(other);
        // A last-handle drop is insufficient while the backend remains cached.
        // Explicit quiescent close flushes/evicts it before recovery.
        crate::storage::close_sled_under(root.path()).unwrap();
        let reopened = DataQueue::open(&path).unwrap();
        assert_eq!(reopened.receive_fifo_bounded(20).unwrap().data, b"second");
        assert!(matches!(
            reopened.receive_fifo_bounded(20),
            Err(DtaqError::Empty)
        ));
    }
    #[test]
    fn poison_survives_last_handle_drop_until_explicit_cache_close() {
        let (root, queue) = fixture();
        queue.snddtaq(b"first").unwrap();
        queue.snddtaq(b"second").unwrap();
        assert!(
            queue
                .pop_fifo(20, true, |db, _| {
                    db.flush()?;
                    Err(DtaqError::InvalidType(
                        "synthetic lost acknowledgement after successful flush".into(),
                    ))
                })
                .is_err()
        );
        let path = queue.path.clone();
        drop(queue);
        let reopened = DataQueue::open(&path).unwrap();
        assert!(
            reopened.read_all().is_err(),
            "implicit same-process reopen cleared poison while backend remained cached"
        );
        assert!(
            crate::storage::close_sled_under(&path).is_err(),
            "cache close must not clear health while a handle remains live"
        );
        drop(reopened);
        crate::storage::close_sled_under(root.path()).unwrap();
        let recovered = DataQueue::open(&path).unwrap();
        assert_eq!(
            recovered
                .read_all()
                .unwrap()
                .into_iter()
                .map(|(_, data)| data)
                .collect::<Vec<_>>(),
            vec![b"second".to_vec()]
        );
        assert_eq!(recovered.receive_fifo_bounded(20).unwrap().data, b"second");
    }
    #[test]
    fn simultaneous_send_receive_retries_only_empty_and_never_duplicates() {
        use std::sync::{
            Barrier,
            atomic::{AtomicUsize, Ordering},
        };
        let (_root, queue) = fixture();
        let queue = Arc::new(queue);
        let producers = AtomicUsize::new(4);
        let barrier = Barrier::new(8);
        let receipts = Mutex::new(Vec::new());
        std::thread::scope(|scope| {
            for producer in 0u8..4 {
                let queue = &queue;
                let barrier = &barrier;
                let producers = &producers;
                scope.spawn(move || {
                    barrier.wait();
                    for index in 0u8..20 {
                        queue.snddtaq(&[producer, index]).unwrap();
                    }
                    producers.fetch_sub(1, Ordering::Release);
                });
            }
            for _ in 0..4 {
                let queue = &queue;
                let barrier = &barrier;
                let producers = &producers;
                let receipts = &receipts;
                scope.spawn(move || {
                    barrier.wait();
                    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
                    loop {
                        match queue.pop_fifo(2, true, |db, entry| {
                            db.flush()?;
                            receipts
                                .lock()
                                .unwrap()
                                .push((entry.sequence, entry.data.clone()));
                            Ok(())
                        }) {
                            Ok(_) => {}
                            Err(DtaqError::Empty) if producers.load(Ordering::Acquire) == 0 => {
                                break;
                            }
                            Err(DtaqError::Empty) => std::thread::yield_now(),
                            Err(error) => panic!("{error}"),
                        }
                        assert!(std::time::Instant::now() < deadline);
                    }
                });
            }
        });
        let receipts = receipts.into_inner().unwrap();
        assert_eq!(receipts.len(), 80);
        assert!(receipts.windows(2).all(|w| w[0].0 < w[1].0));
        for producer in 0u8..4 {
            assert_eq!(
                receipts
                    .iter()
                    .filter(|(_, v)| v[0] == producer)
                    .map(|(_, v)| v[1])
                    .collect::<Vec<_>>(),
                (0u8..20).collect::<Vec<_>>()
            );
        }
    }
    #[test]
    fn concurrent_producers_and_consumers_have_unique_ordered_linearization() {
        let (_root, queue) = fixture();
        let queue = Arc::new(queue);
        std::thread::scope(|scope| {
            for producer in 0u8..4 {
                let queue = queue.clone();
                scope.spawn(move || {
                    for index in 0u8..20 {
                        queue.snddtaq(&[producer, index]).unwrap();
                    }
                });
            }
        });
        let expected = queue.read_all().unwrap();
        assert_eq!(expected.len(), 80);
        for producer in 0u8..4 {
            assert_eq!(
                expected
                    .iter()
                    .filter(|(_, v)| v[0] == producer)
                    .map(|(_, v)| v[1])
                    .collect::<Vec<_>>(),
                (0u8..20).collect::<Vec<_>>()
            );
        }
        let receipt_order = Mutex::new(Vec::new());
        let returned = Mutex::new(Vec::new());
        std::thread::scope(|scope| {
            for _ in 0..4 {
                let queue = &queue;
                let receipt_order = &receipt_order;
                let returned = &returned;
                scope.spawn(move || {
                    loop {
                        let result = queue.pop_fifo(2, true, |db, entry| {
                            db.flush()?;
                            receipt_order
                                .lock()
                                .unwrap()
                                .push((entry.sequence, entry.data.clone()));
                            Ok(())
                        });
                        match result {
                            Ok(entry) => {
                                returned.lock().unwrap().push((entry.sequence, entry.data))
                            }
                            Err(DtaqError::Empty) => break,
                            Err(error) => panic!("{error}"),
                        }
                    }
                });
            }
        });
        let mut actual = returned.into_inner().unwrap();
        actual.sort_by_key(|(seq, _)| *seq);
        assert_eq!(actual, expected);
        assert_eq!(receipt_order.into_inner().unwrap(), expected);
        assert!(matches!(queue.rcvdtaq(0), Err(DtaqError::Empty)));
    }
}
