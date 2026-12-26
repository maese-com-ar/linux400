//! Select the lowest matching binary key and use FIFO order within that key.
//! Applications remain responsible for handling duplicate effects.
use super::*;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, OnceLock},
};
pub(super) const KEY_LENGTH: &str = "user.l400.dtaq.keylen";
/// Compare key bytes lexicographically without applying a character collation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyOrder {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}
impl std::str::FromStr for KeyOrder {
    type Err = DtaqError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "EQ" => Ok(Self::Eq),
            "NE" => Ok(Self::Ne),
            "LT" => Ok(Self::Lt),
            "LE" => Ok(Self::Le),
            "GT" => Ok(Self::Gt),
            "GE" => Ok(Self::Ge),
            _ => Err(invalid("KEYORDER must be EQ/NE/LT/LE/GT/GE")),
        }
    }
}
impl KeyOrder {
    pub fn matches(self, candidate: &[u8], search: &[u8]) -> bool {
        match self {
            Self::Eq => candidate == search,
            Self::Ne => candidate != search,
            Self::Lt => candidate < search,
            Self::Le => candidate <= search,
            Self::Gt => candidate > search,
            Self::Ge => candidate >= search,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Eq => "EQ",
            Self::Ne => "NE",
            Self::Lt => "LT",
            Self::Le => "LE",
            Self::Gt => "GT",
            Self::Ge => "GE",
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyedEntry {
    pub key: Vec<u8>,
    pub sequence: u64,
    pub data: Vec<u8>,
}
type Health = Arc<Mutex<bool>>;
struct RegisteredHealth {
    health: Health,
    // Retained until backend flush/eviction commits, including failed constructors.
    lifetime: Option<crate::service::lifetime::Lease>,
}
#[derive(Default)]
struct Registry(Mutex<HashMap<std::path::PathBuf, RegisteredHealth>>);
impl Registry {
    fn health(&self, path: &Path) -> Result<Health, DtaqError> {
        let mut entries = self
            .0
            .lock()
            .map_err(|_| invalid("Queue health registry unavailable; process recovery required"))?;
        let caller = crate::storage::runtime_lifetime();
        let mut key = match &caller {
            Some(lease) => lease.storage_path(path).map_err(StorageError::from)?,
            None => path.to_path_buf(),
        };
        if caller.is_none()
            && let Ok(canonical) = std::fs::canonicalize(path)
            && entries
                .get(&canonical)
                .is_some_and(|entry| entry.lifetime.is_some())
        {
            key = canonical;
        }
        if let Some(entry) = entries.get(&key) {
            match (&entry.lifetime, &caller) {
                (Some(original), Some(caller)) if original.same_original(caller) => {
                    original.check().map_err(StorageError::from)?;
                }
                (None, None) => {}
                _ => {
                    return Err(invalid(
                        "DTAQ health original lifetime mismatch; no adoption",
                    ));
                }
            }
            return Ok(entry.health.clone());
        }
        let health = Arc::new(Mutex::new(false));
        entries.insert(
            key,
            RegisteredHealth {
                health: health.clone(),
                lifetime: caller,
            },
        );
        Ok(health)
    }

    fn quiesce(&self, root: &Path) -> Result<HealthClose<'_>, DtaqError> {
        self.quiesce_mode(root, false)
    }
    fn quiesce_mode(&self, root: &Path, canonical: bool) -> Result<HealthClose<'_>, DtaqError> {
        let entries = self
            .0
            .lock()
            .map_err(|_| invalid("Queue health registry unavailable; process recovery required"))?;
        if entries.iter().any(|(path, health)| {
            health_path_matches(path, root, canonical) && Arc::strong_count(&health.health) > 1
        }) {
            return Err(invalid(
                "Active data queue handles; stop users before cache close",
            ));
        }
        Ok(HealthClose {
            entries,
            root: root.into(),
            canonical,
        })
    }
}
fn health_path_matches(path: &Path, root: &Path, canonical: bool) -> bool {
    fn resolved(path: &Path) -> std::path::PathBuf {
        std::fs::canonicalize(path).unwrap_or_else(|_| {
            path.parent()
                .and_then(|p| std::fs::canonicalize(p).ok())
                .zip(path.file_name())
                .map(|(p, n)| p.join(n))
                .unwrap_or_else(|| path.into())
        })
    }
    path.starts_with(root) || (canonical && resolved(path).starts_with(resolved(root)))
}
fn registry() -> &'static Registry {
    static LIVE: OnceLock<Registry> = OnceLock::new();
    LIVE.get_or_init(Registry::default)
}
pub(super) fn health(path: &Path) -> Result<Health, DtaqError> {
    registry().health(path)
}
/// Keep registration excluded through backend flush/eviction. On any error,
/// dropping this gate preserves all health decisions, including poison.
pub(crate) struct HealthClose<'a> {
    entries: MutexGuard<'a, HashMap<std::path::PathBuf, RegisteredHealth>>,
    root: std::path::PathBuf,
    canonical: bool,
}
impl HealthClose<'_> {
    pub(crate) fn ensure_healthy(&self) -> Result<(), DtaqError> {
        for (_, health) in self
            .entries
            .iter()
            .filter(|(path, _)| health_path_matches(path, &self.root, self.canonical))
        {
            let poisoned = health
                .health
                .lock()
                .map_err(|_| invalid("Queue health unavailable; explicit recovery required"))?;
            if *poisoned {
                return Err(invalid(
                    "Queue persistence uncertain; backup cannot acknowledge recovery",
                ));
            }
        }
        Ok(())
    }
    pub(crate) fn commit(mut self) {
        self.entries
            .retain(|path, _| !health_path_matches(path, &self.root, self.canonical));
    }
}
pub(crate) fn quiesce_health_for_backup(root: &Path) -> Result<HealthClose<'static>, DtaqError> {
    registry().quiesce_mode(root, true)
}
pub(crate) fn quiesce_health_under(root: &Path) -> Result<HealthClose<'static>, DtaqError> {
    registry().quiesce(root)
}
pub(super) fn length(path: &Path) -> Result<Option<usize>, DtaqError> {
    let value = crate::storage::read_u32_attr(path, KEY_LENGTH)?;
    match value {
        None => Ok(None),
        Some(v) if (1..=256).contains(&v) => Ok(Some(v as usize)),
        _ => Err(DtaqError::InvalidType("Invalid keyed DTAQ metadata".into())),
    }
}
fn invalid(s: &str) -> DtaqError {
    DtaqError::InvalidType(s.into())
}
impl DataQueue {
    pub fn key_length(&self) -> Option<usize> {
        self.key_length
    }
    fn keyed_tree(&self, key: &[u8]) -> Result<(&Db, &Tree), DtaqError> {
        self.check_lifetime()?;
        if self.key_length != Some(key.len()) {
            return Err(invalid(
                "Exact configured key length required; no padding or truncation",
            ));
        }
        if length(&self.path)? != self.key_length {
            return Err(invalid("DTAQ key layout changed; no implicit migration"));
        }
        match &self.storage {
            DataQueueStorage::Sled { db, tree } => Ok((db, tree)),
            _ => Err(invalid("Keyed backend unavailable")),
        }
    }
    pub(super) fn queue_guard(&self) -> Result<std::sync::MutexGuard<'_, bool>, DtaqError> {
        self.check_lifetime()?;
        let guard = self
            .health
            .lock()
            .map_err(|_| invalid("Queue poisoned; explicit recovery required"))?;
        self.check_lifetime()?;
        if *guard {
            return Err(invalid(
                "Queue persistence uncertain; no automatic retry/reopen",
            ));
        }
        self.check_entry_definition()?;
        self.check_capacity_definition()?;
        self.check_byte_capacity_definition()?;
        self.capacity_count()?;
        Ok(guard)
    }
    pub fn send_keyed(&self, key: &[u8], data: &[u8]) -> Result<(), DtaqError> {
        self.send_keyed_using(key, data, |db| {
            db.flush()?;
            Ok(())
        })
    }
    fn send_keyed_using(
        &self,
        key: &[u8],
        data: &[u8],
        flush: impl FnOnce(&Db) -> Result<(), DtaqError>,
    ) -> Result<(), DtaqError> {
        let (db, tree) = self.keyed_tree(key)?;
        if data.is_empty() || data.len() > 64512 {
            return Err(invalid("Keyed entry length must be 1..64512"));
        }
        let mut guard = self.queue_guard()?;
        require_queue_authority(
            self.path
                .parent()
                .ok_or_else(|| invalid("Missing DTAQ library"))?,
            crate::auth::L400Authority::Use,
        )?;
        require_queue_authority(&self.path, crate::auth::L400Authority::Change)?;
        if crate::cancellation::requested() {
            return Err(DtaqError::Cancelled);
        }
        self.check_entry_length(data.len())?;
        self.require_entry_space(data.len())?;
        let effect = (|| {
            let id = db.generate_id()?;
            let mut stored = key.to_vec();
            stored.extend_from_slice(&id.to_be_bytes());
            tree.insert(stored, data)?;
            flush(db)?;
            Ok(())
        })();
        if effect.is_err() {
            *guard = true;
        }
        effect
    }
    /// Consumes one matching committed entry; an ACK failure must never replay.
    pub fn receive_keyed_eq(
        &self,
        key: &[u8],
        wait: i32,
        peek: bool,
    ) -> Result<Vec<u8>, DtaqError> {
        self.receive_keyed(key, KeyOrder::Eq, wait, peek)
            .map(|entry| entry.data)
    }
    /// Lowest qualifying binary key, FIFO within equal keys. Returns chosen key;
    /// preserve the original search threshold to repeat the same query.
    pub fn receive_keyed(
        &self,
        key: &[u8],
        order: KeyOrder,
        wait: i32,
        peek: bool,
    ) -> Result<KeyedEntry, DtaqError> {
        self.keyed_tree(key)?;
        if !(0..=30).contains(&wait) {
            return Err(DtaqError::InvalidWait);
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(wait as u64);
        loop {
            match self.receive_keyed_bounded(key, order, 64512, peek) {
                Err(DtaqError::Empty) if wait != 0 => {
                    #[cfg(test)]
                    observe_empty();
                }
                other => return other,
            }
            if std::time::Instant::now() >= deadline {
                return Err(DtaqError::Timeout);
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    /// Nonblocking: bound the selected entry before peek/removal, without
    /// skipping it. A limit error is definite no-effect, not a poisoned queue.
    pub fn receive_keyed_bounded(
        &self,
        key: &[u8],
        order: KeyOrder,
        maximum: usize,
        peek: bool,
    ) -> Result<KeyedEntry, DtaqError> {
        if maximum > 64512 {
            return Err(invalid("MAXLEN must be 0..64512"));
        }
        let (db, tree) = self.keyed_tree(key)?;
        let mut guard = self.queue_guard()?;
        require_queue_authority(
            self.path
                .parent()
                .ok_or_else(|| invalid("Missing DTAQ library"))?,
            crate::auth::L400Authority::Use,
        )?;
        require_queue_authority(
            &self.path,
            if peek {
                crate::auth::L400Authority::Use
            } else {
                crate::auth::L400Authority::Change
            },
        )?;
        if crate::cancellation::requested() {
            return Err(DtaqError::Cancelled);
        }
        loop {
            let row = if order == KeyOrder::Eq {
                tree.scan_prefix(key).next().transpose()?
            } else {
                let mut selected = None;
                for row in tree.iter() {
                    let (stored, data) = row?;
                    self.keyed_sequence(key, &stored, &data)?;
                    if order.matches(&stored[..key.len()], key) {
                        selected = Some((stored, data));
                        break;
                    }
                }
                selected
            };
            let Some((stored, data)) = row else {
                return Err(DtaqError::Empty);
            };
            let sequence = self.keyed_sequence(key, &stored, &data)?;
            if data.len() > maximum {
                return Err(DtaqError::ReceiveLimit);
            }
            let entry = KeyedEntry {
                key: stored[..key.len()].to_vec(),
                sequence,
                data: data.to_vec(),
            };
            if peek {
                return Ok(entry);
            }
            match tree.compare_and_swap(&stored, Some(data.as_ref()), None as Option<&[u8]>) {
                Ok(Ok(())) => {
                    if let Err(e) = db.flush() {
                        *guard = true;
                        return Err(e.into());
                    }
                    return Ok(entry);
                }
                Ok(Err(_)) => continue,
                Err(e) => {
                    *guard = true;
                    return Err(e.into());
                }
            }
        }
    }
    fn keyed_sequence(&self, key: &[u8], stored: &[u8], data: &[u8]) -> Result<u64, DtaqError> {
        self.check_entry_length(data.len())?;
        if stored.len() != key.len() + 8 || data.is_empty() || data.len() > 64512 {
            return Err(invalid("Corrupt keyed DTAQ entry"));
        }
        decode_queue_key(&stored[key.len()..])
    }
    /// Bounded, non-consuming view for one exact binary key.
    pub fn read_keyed_eq_bounded(
        &self,
        key: &[u8],
        entries: usize,
        bytes: usize,
    ) -> Result<Vec<(u64, Vec<u8>)>, DtaqError> {
        self.read_keyed_bounded(key, KeyOrder::Eq, entries, bytes)
            .map(|rows| rows.into_iter().map(|e| (e.sequence, e.data)).collect())
    }
    /// Ordered, bounded and non-consuming relational view; returns actual keys.
    pub fn read_keyed_bounded(
        &self,
        key: &[u8],
        order: KeyOrder,
        entries: usize,
        bytes: usize,
    ) -> Result<Vec<KeyedEntry>, DtaqError> {
        let (_, tree) = self.keyed_tree(key)?;
        let _guard = self.queue_guard()?;
        require_queue_authority(
            self.path
                .parent()
                .ok_or_else(|| invalid("Missing DTAQ library"))?,
            crate::auth::L400Authority::Use,
        )?;
        require_queue_authority(&self.path, crate::auth::L400Authority::Use)?;
        let mut result = Vec::new();
        let mut total = 0usize;
        let iterator = if order == KeyOrder::Eq {
            tree.scan_prefix(key)
        } else {
            tree.iter()
        };
        for row in iterator {
            let (stored, data) = row?;
            let sequence = self.keyed_sequence(key, &stored, &data)?;
            let actual = &stored[..key.len()];
            if !order.matches(actual, key) {
                continue;
            }
            total = total
                .checked_add(data.len() + if order == KeyOrder::Eq { 0 } else { key.len() })
                .filter(|n| *n <= bytes)
                .ok_or(DtaqError::DisplayLimit)?;
            if result.len() >= entries {
                return Err(DtaqError::DisplayLimit);
            }
            result.push(KeyedEntry {
                key: actual.to_vec(),
                sequence,
                data: data.to_vec(),
            });
        }
        Ok(result)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (tempfile::TempDir, DataQueue) {
        let root = tempfile::tempdir().unwrap();
        let lib = crate::object::create_library(root.path(), "QGPL").unwrap();
        let q = crtdtaq_keyed(&lib, "KEYED", 2).unwrap();
        (root, q)
    }
    #[test]
    fn bounded_selection_preserves_oversize_candidate_without_skipping_for_all_orders() {
        for (order, search) in [
            (KeyOrder::Eq, b"BB"),
            (KeyOrder::Ne, b"ZZ"),
            (KeyOrder::Lt, b"ZZ"),
            (KeyOrder::Le, b"BB"),
            (KeyOrder::Gt, b"AA"),
            (KeyOrder::Ge, b"BB"),
        ] {
            let (_root, q) = fixture();
            q.send_keyed(b"BB", b"large").unwrap();
            q.send_keyed(b"BB", b"x").unwrap();
            q.send_keyed(b"CC", b"y").unwrap();
            assert!(matches!(
                q.receive_keyed_bounded(search, order, 1, false),
                Err(DtaqError::ReceiveLimit)
            ));
            assert!(matches!(
                q.receive_keyed_bounded(search, order, 1, true),
                Err(DtaqError::ReceiveLimit)
            ));
            let first = q.receive_keyed_bounded(search, order, 5, true).unwrap();
            assert_eq!(first.key, b"BB");
            assert_eq!(first.data, b"large");
            assert_eq!(
                q.receive_keyed_bounded(search, order, 5, false).unwrap(),
                first
            );
            assert_eq!(
                q.receive_keyed_bounded(b"BB", KeyOrder::Eq, 1, false)
                    .unwrap()
                    .data,
                b"x"
            );
            assert_eq!(
                q.receive_keyed_bounded(b"CC", KeyOrder::Eq, 1, false)
                    .unwrap()
                    .data,
                b"y"
            );
        }
    }
    #[test]
    fn bounded_keyed_zero_max_nonmatching_payload_and_cancellation_are_definite_no_effect() {
        let (_root, q) = fixture();
        q.send_keyed(b"AA", b"not-selected-large").unwrap();
        q.send_keyed(b"BB", &[0, 255]).unwrap();
        assert!(
            q.receive_keyed_bounded(b"BB", KeyOrder::Eq, 64513, false)
                .is_err()
        );
        assert!(matches!(
            q.receive_keyed_bounded(b"BB", KeyOrder::Ge, 0, false),
            Err(DtaqError::ReceiveLimit)
        ));
        crate::cancellation::scope(Arc::new(std::sync::atomic::AtomicBool::new(true)), || {
            assert!(matches!(
                q.receive_keyed_bounded(b"BB", KeyOrder::Ge, 2, false),
                Err(DtaqError::Cancelled)
            ))
        });
        assert_eq!(
            q.receive_keyed_bounded(b"BB", KeyOrder::Ge, 2, false)
                .unwrap()
                .data,
            [0, 255]
        );
        let maximum = vec![255; 64512];
        q.send_keyed(b"CC", &maximum).unwrap();
        assert!(matches!(
            q.receive_keyed_bounded(b"CC", KeyOrder::Eq, 64511, false),
            Err(DtaqError::ReceiveLimit)
        ));
        assert_eq!(
            q.receive_keyed_bounded(b"CC", KeyOrder::Eq, 64512, false)
                .unwrap()
                .data,
            maximum
        );
        assert_eq!(
            q.receive_keyed_eq(b"AA", 0, false).unwrap(),
            b"not-selected-large"
        );
    }
    #[test]
    fn bounded_competing_consumers_never_skip_or_duplicate_selected_entries() {
        let (_root, q) = fixture();
        for n in 0u32..100 {
            q.send_keyed(b"AA", &n.to_be_bytes()).unwrap();
        }
        q.send_keyed(b"BB", b"other").unwrap();
        let q = Arc::new(q);
        let workers: Vec<_> = (0..8)
            .map(|_| {
                let q = q.clone();
                std::thread::spawn(move || {
                    let mut received = vec![];
                    loop {
                        match q.receive_keyed_bounded(b"AA", KeyOrder::Eq, 1, false) {
                            Err(DtaqError::ReceiveLimit) | Err(DtaqError::Empty) => {}
                            other => panic!("unexpected validation result {other:?}"),
                        }
                        match q.receive_keyed_bounded(b"AA", KeyOrder::Eq, 4, false) {
                            Ok(e) => received.push(u32::from_be_bytes(e.data.try_into().unwrap())),
                            Err(DtaqError::Empty) => break,
                            other => panic!("unexpected receive {other:?}"),
                        }
                    }
                    received
                })
            })
            .collect();
        let mut received: Vec<_> = workers
            .into_iter()
            .flat_map(|w| w.join().unwrap())
            .collect();
        received.sort_unstable();
        assert_eq!(received, (0..100).collect::<Vec<_>>());
        assert_eq!(q.receive_keyed_eq(b"BB", 0, false).unwrap(), b"other");
    }
    #[test]
    fn exact_binary_keys_peek_consume_fifo_and_survive_reopen() {
        let (root, q) = fixture();
        q.send_keyed(&[0, 255], b"one\0").unwrap();
        q.send_keyed(&[1, 255], b"other").unwrap();
        q.send_keyed(&[0, 255], b"two").unwrap();
        assert_eq!(q.receive_keyed_eq(&[0, 255], 0, true).unwrap(), b"one\0");
        assert_eq!(q.receive_keyed_eq(&[0, 255], 0, true).unwrap(), b"one\0");
        assert_eq!(q.read_keyed_eq_bounded(&[0, 255], 10, 10).unwrap().len(), 2);
        assert_eq!(q.receive_keyed_eq(&[0, 255], 0, false).unwrap(), b"one\0");
        drop(q);
        crate::storage::close_sled_under(root.path()).unwrap();
        let q = DataQueue::open(&root.path().join("QGPL/KEYED")).unwrap();
        assert_eq!(q.receive_keyed_eq(&[0, 255], 0, false).unwrap(), b"two");
        assert!(matches!(
            q.receive_keyed_eq(&[0, 255], 0, false),
            Err(DtaqError::Empty)
        ));
        assert_eq!(q.receive_keyed_eq(&[1, 255], 0, false).unwrap(), b"other");
    }
    #[test]
    fn concurrent_consumers_deliver_each_committed_entry_once_without_touching_other_keys() {
        let (_root, q) = fixture();
        for n in 0u32..100 {
            q.send_keyed(b"AA", &n.to_be_bytes()).unwrap();
        }
        q.send_keyed(b"AB", b"retained").unwrap();
        let q = Arc::new(q);
        let threads: Vec<_> = (0..8)
            .map(|_| {
                let q = q.clone();
                std::thread::spawn(move || {
                    let mut got = Vec::new();
                    loop {
                        match q.receive_keyed_eq(b"AA", 0, false) {
                            Ok(data) => got.push(u32::from_be_bytes(data.try_into().unwrap())),
                            Err(DtaqError::Empty) => break,
                            Err(e) => panic!("{e}"),
                        }
                    }
                    got
                })
            })
            .collect();
        let mut all: Vec<_> = threads
            .into_iter()
            .flat_map(|t| t.join().unwrap())
            .collect();
        all.sort();
        assert_eq!(all, (0u32..100).collect::<Vec<_>>());
        assert_eq!(q.receive_keyed_eq(b"AB", 0, true).unwrap(), b"retained");
    }
    #[test]
    fn invalid_layout_limits_and_cancellation_preserve_entries() {
        let (_root, q) = fixture();
        q.send_keyed(b"AA", b"retained").unwrap();
        assert!(q.send_keyed(b"A", b"bad").is_err());
        assert!(q.send_keyed(b"AA", b"").is_err());
        assert!(q.send_keyed(b"AA", &vec![1; 64513]).is_err());
        assert!(q.snddtaq(b"unkeyed").is_err());
        assert!(q.rcvdtaq(0).is_err());
        assert!(q.read_all().is_err());
        assert!(q.receive_keyed_eq(b"AA", -1, false).is_err());
        assert!(matches!(
            q.read_keyed_eq_bounded(b"AA", 0, 100),
            Err(DtaqError::DisplayLimit)
        ));
        assert!(matches!(
            q.read_keyed_eq_bounded(b"AA", 10, 1),
            Err(DtaqError::DisplayLimit)
        ));
        crate::cancellation::scope(Arc::new(std::sync::atomic::AtomicBool::new(true)), || {
            assert!(matches!(
                q.receive_keyed_eq(b"AA", 30, false),
                Err(DtaqError::Cancelled)
            ));
        });
        assert_eq!(q.receive_keyed_eq(b"AA", 0, true).unwrap(), b"retained");
        xattr::set(&q.path, KEY_LENGTH, b"3").unwrap();
        assert!(q.receive_keyed_eq(b"AA", 0, false).is_err());
        xattr::set(&q.path, KEY_LENGTH, b"2").unwrap();
        assert_eq!(q.receive_keyed_eq(b"AA", 0, false).unwrap(), b"retained");
    }
    #[test]
    fn committed_send_with_uncertain_reply_poison_is_shared_and_explicit_reopen_never_resends() {
        let (root, q) = fixture();
        let peer = DataQueue::open(&q.path).unwrap();
        assert!(
            q.send_keyed_using(b"AA", b"once", |db| {
                db.flush()?;
                Err(invalid("injected after durable write"))
            })
            .is_err()
        );
        assert!(q.receive_keyed_eq(b"AA", 0, true).is_err());
        assert!(peer.send_keyed(b"AA", b"retry").is_err());
        let opened = DataQueue::open(&q.path).unwrap();
        assert!(opened.receive_keyed_eq(b"AA", 0, false).is_err());
        drop(opened);
        drop(peer);
        drop(q);
        crate::storage::close_sled_under(root.path()).unwrap();
        let q = DataQueue::open(&root.path().join("QGPL/KEYED")).unwrap();
        assert_eq!(q.receive_keyed_eq(b"AA", 0, false).unwrap(), b"once");
        assert!(matches!(
            q.receive_keyed_eq(b"AA", 0, false),
            Err(DtaqError::Empty)
        ));
    }
    #[test]
    fn dropped_keyed_send_poison_blocks_implicit_reopen_and_other_queue_is_independent() {
        let (root, q) = fixture();
        let other = crtdtaq_keyed(&root.path().join("QGPL"), "OTHER", 2).unwrap();
        other.send_keyed(b"BB", b"unrelated").unwrap();
        let path = q.path.clone();
        assert!(
            q.send_keyed_using(b"AA", b"once", |db| {
                db.flush()?;
                Err(invalid(
                    "synthetic lost acknowledgement after successful flush",
                ))
            })
            .is_err()
        );
        drop(q);
        let reopened = DataQueue::open(&path).unwrap();
        assert!(reopened.send_keyed(b"AA", b"retry").is_err());
        assert!(
            reopened
                .receive_keyed(b"AA", KeyOrder::Eq, 0, true)
                .is_err()
        );
        assert_eq!(
            other.receive_keyed_eq(b"BB", 0, false).unwrap(),
            b"unrelated"
        );
        assert!(crate::storage::close_sled_under(&path).is_err());
        drop(reopened);
        crate::storage::close_sled_under(&path).unwrap();
        let recovered = DataQueue::open(&path).unwrap();
        assert_eq!(
            recovered.receive_keyed_eq(b"AA", 0, false).unwrap(),
            b"once"
        );
        assert!(matches!(
            recovered.receive_keyed_eq(b"AA", 0, false),
            Err(DtaqError::Empty)
        ));
    }
    #[test]
    fn quiescent_close_preserves_healthy_data_and_refuses_live_or_constructing_handles() {
        let (root, q) = fixture();
        q.send_keyed(b"AA", b"kept").unwrap();
        let path = q.path.clone();
        let peer = DataQueue::open(&path).unwrap();
        drop(q);
        assert!(crate::storage::close_sled_under(&path).is_err());
        assert_eq!(peer.receive_keyed_eq(b"AA", 0, true).unwrap(), b"kept");
        drop(peer);
        // The constructor acquires exactly this lease before cache access.
        let constructing = health(&path).unwrap();
        assert!(crate::storage::close_sled_under(&path).is_err());
        drop(constructing);
        crate::storage::close_sled_under(&path).unwrap();
        let recovered = DataQueue::open(&path).unwrap();
        assert_eq!(
            recovered.receive_keyed_eq(b"AA", 0, false).unwrap(),
            b"kept"
        );
        drop(recovered);
        crate::storage::close_sled_under(&path).unwrap();
        std::fs::remove_dir_all(&path).unwrap();
        let fresh = crtdtaq_keyed(&root.path().join("QGPL"), "KEYED", 2).unwrap();
        assert!(matches!(
            fresh.receive_keyed_eq(b"AA", 0, false),
            Err(DtaqError::Empty)
        ));
        fresh.send_keyed(b"AA", b"fresh").unwrap();
        assert_eq!(fresh.receive_keyed_eq(b"AA", 0, false).unwrap(), b"fresh");
    }
    #[test]
    fn poisoned_registry_fails_closed_without_clearing_existing_health() {
        // Private memory fixture only; do not poison the live global registry.
        let registry = Arc::new(Registry::default());
        let path = Path::new("synthetic-queue");
        let lease = registry.health(path).unwrap();
        *lease.lock().unwrap() = true;
        let peer = registry.clone();
        assert!(
            std::thread::spawn(move || {
                let _held = peer.0.lock().unwrap();
                panic!("synthetic local registry failure");
            })
            .join()
            .is_err()
        );
        assert!(registry.health(path).is_err());
        assert!(registry.quiesce(path).is_err());
        assert!(*lease.lock().unwrap());
    }
    #[test]
    fn waiting_equal_key_ignores_other_keys() {
        let (_root, q) = fixture();
        let q = Arc::new(q);
        let waiting = q.clone();
        let thread = std::thread::spawn(move || waiting.receive_keyed_eq(b"AA", 2, false));
        q.send_keyed(b"AB", b"wrong").unwrap();
        q.send_keyed(b"AA", b"right").unwrap();
        assert_eq!(thread.join().unwrap().unwrap(), b"right");
        assert_eq!(q.receive_keyed_eq(b"AB", 0, true).unwrap(), b"wrong");
    }
    fn ibm_example() -> (tempfile::TempDir, DataQueue) {
        let root = tempfile::tempdir().unwrap();
        let lib = crate::object::create_library(root.path(), "QGPL").unwrap();
        let q = crtdtaq_keyed(&lib, "KEYED", 3).unwrap();
        for (key, data) in [
            (b"GGG", b"1"),
            (b"XXX", b"2"),
            (b"AAA", b"3"),
            (b"GGG", b"4"),
        ] {
            q.send_keyed(key, data).unwrap();
        }
        (root, q)
    }
    #[test]
    fn every_comparison_selects_lowest_qualifying_key_and_peek_does_not_consume() {
        for (order, key, data) in [
            (KeyOrder::Eq, b"GGG", b"1"),
            (KeyOrder::Ne, b"AAA", b"3"),
            (KeyOrder::Lt, b"AAA", b"3"),
            (KeyOrder::Le, b"AAA", b"3"),
            (KeyOrder::Gt, b"XXX", b"2"),
            (KeyOrder::Ge, b"GGG", b"1"),
        ] {
            let (_root, q) = ibm_example();
            let first = q.receive_keyed(b"GGG", order, 0, true).unwrap();
            assert_eq!(first.key, key);
            assert_eq!(first.data, data);
            assert_eq!(q.receive_keyed(b"GGG", order, 0, true).unwrap(), first);
            assert_eq!(q.receive_keyed(b"GGG", order, 0, false).unwrap(), first);
        }
    }
    #[test]
    fn ibm_le_example_survives_recovery_and_search_threshold_is_not_overwritten() {
        let (root, q) = ibm_example();
        let selected = q.receive_keyed(b"XXX", KeyOrder::Le, 0, false).unwrap();
        assert_eq!(selected.key, b"AAA");
        assert_eq!(selected.data, b"3");
        assert!(matches!(
            q.receive_keyed(&selected.key, KeyOrder::Le, 0, false),
            Err(DtaqError::Empty)
        ));
        drop(q);
        crate::storage::close_sled_under(root.path()).unwrap();
        let q = DataQueue::open(&root.path().join("QGPL/KEYED")).unwrap();
        for (key, data) in [(b"GGG", b"1"), (b"GGG", b"4"), (b"XXX", b"2")] {
            let entry = q.receive_keyed(b"XXX", KeyOrder::Le, 0, false).unwrap();
            assert_eq!(entry.key, key);
            assert_eq!(entry.data, data);
        }
        assert!(matches!(
            q.receive_keyed(b"XXX", KeyOrder::Le, 0, false),
            Err(DtaqError::Empty)
        ));
    }
    #[test]
    fn binary_order_is_unsigned_and_strict_bounds_never_select_equal_key() {
        let (_root, q) = fixture();
        for (key, data) in [
            ([0, 255], b"high"),
            ([0, 128], b"mid!"),
            ([0, 127], b"low!"),
        ] {
            q.send_keyed(&key, data).unwrap();
        }
        assert_eq!(
            q.receive_keyed(&[0, 255], KeyOrder::Le, 0, true)
                .unwrap()
                .key,
            [0, 127]
        );
        assert_eq!(
            q.receive_keyed(&[0, 128], KeyOrder::Ge, 0, true)
                .unwrap()
                .key,
            [0, 128]
        );
        assert_eq!(
            q.receive_keyed(&[0, 128], KeyOrder::Gt, 0, true)
                .unwrap()
                .key,
            [0, 255]
        );
        assert!(matches!(
            q.receive_keyed(&[0, 127], KeyOrder::Lt, 0, false),
            Err(DtaqError::Empty)
        ));
        assert!(matches!(
            q.receive_keyed(&[0, 255], KeyOrder::Gt, 0, false),
            Err(DtaqError::Empty)
        ));
    }
    #[test]
    fn concurrent_relational_consumers_preserve_distinct_entries_and_nonmatching_key() {
        let (_root, q) = fixture();
        for n in 0u32..100 {
            q.send_keyed(&[0, (n % 10) as u8], &n.to_be_bytes())
                .unwrap();
        }
        q.send_keyed(&[255, 255], b"retained").unwrap();
        let q = Arc::new(q);
        let threads: Vec<_> = (0..8)
            .map(|_| {
                let q = q.clone();
                std::thread::spawn(move || {
                    let mut values = Vec::new();
                    loop {
                        match q.receive_keyed(&[0, 9], KeyOrder::Le, 0, false) {
                            Ok(e) => {
                                assert!(e.key <= [0, 9].to_vec());
                                values.push(u32::from_be_bytes(e.data.try_into().unwrap()));
                            }
                            Err(DtaqError::Empty) => break,
                            Err(e) => panic!("{e}"),
                        }
                    }
                    values
                })
            })
            .collect();
        let mut all: Vec<_> = threads
            .into_iter()
            .flat_map(|t| t.join().unwrap())
            .collect();
        all.sort();
        assert_eq!(all, (0u32..100).collect::<Vec<_>>());
        assert_eq!(
            q.receive_keyed(&[255, 255], KeyOrder::Eq, 0, true)
                .unwrap()
                .data,
            b"retained"
        );
    }
    #[test]
    fn relational_view_limits_are_joint_key_payload_and_never_consume() {
        let (_root, q) = ibm_example();
        assert!(matches!(
            q.read_keyed_bounded(b"XXX", KeyOrder::Le, 3, 100),
            Err(DtaqError::DisplayLimit)
        ));
        assert!(matches!(
            q.read_keyed_bounded(b"XXX", KeyOrder::Le, 10, 3),
            Err(DtaqError::DisplayLimit)
        ));
        assert_eq!(
            q.receive_keyed(b"XXX", KeyOrder::Le, 0, true).unwrap().data,
            b"3"
        );
    }
    #[test]
    fn backup_preserves_poison_across_dropped_handles_and_canonical_aliases() {
        let (root, q) = fixture();
        let path = q.path.clone();
        assert!(
            q.send_keyed_using(b"AA", b"once", |db| {
                db.flush()?;
                Err(invalid("synthetic lost reply after durable effect"))
            })
            .is_err()
        );
        drop(q);
        let alias = root.path().join("QGPL/../QGPL/KEYED");
        assert!(crate::storage::quiesce_sled_for_backup(&alias).is_err());
        let output = root.path().join("blocked-backup.bin");
        assert!(crate::dtaq::backup::capture(root.path(), "QGPL/KEYED", &output).is_err());
        assert!(!output.exists());
        let q = DataQueue::open(&path).unwrap();
        assert!(q.send_keyed(b"AA", b"retry").is_err());
        drop(q);
        crate::storage::close_sled_under(&path).unwrap();
        let q = DataQueue::open(&path).unwrap();
        assert_eq!(q.receive_keyed_eq(b"AA", 0, false).unwrap(), b"once");
        assert!(matches!(
            q.receive_keyed_eq(b"AA", 0, false),
            Err(DtaqError::Empty)
        ));
    }
}
