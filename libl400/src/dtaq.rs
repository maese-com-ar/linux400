pub mod backup;
mod byte_capacity;
mod capacity;
mod fifo;
mod keyed;
mod limits;
use crate::bdb_native::{BdbError, BdbHandle};
use crate::object::{ObjectError, catalog_object};
use crate::storage::{
    L400_DATA_FORMAT_VERSION, L400_DATA_FORMAT_VERSION_ATTR, StorageBackend, StorageError,
    default_storage_backend, open_sled_db, read_storage_backend, write_storage_backend,
    write_u32_attr,
};
use crate::storage::{SledDb as Db, SledTree as Tree};
use crate::zfs::{ZfsError, get_objtype, validate_objtype};
pub use fifo::FifoEntry;
pub(crate) use keyed::{HealthClose, quiesce_health_for_backup, quiesce_health_under};
pub use keyed::{KeyOrder, KeyedEntry};
use std::path::Path;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum DtaqError {
    #[error("ZFS Metadata Error: {0}")]
    Zfs(#[from] ZfsError),
    #[error("Sled Error: {0}")]
    Sled(#[from] sled::Error),
    #[error("Berkeley DB Error: {0}")]
    Bdb(#[from] BdbError),
    #[error("Invalid Object Type: {0}")]
    InvalidType(String),
    #[error("Object Error: {0}")]
    Object(#[from] ObjectError),
    #[error("Already Exists")]
    AlreadyExists,
    #[error("Invalid wait time")]
    InvalidWait,
    #[error("Authority insufficient: {0}")]
    Authority(String),
    #[error("Timeout")]
    Timeout,
    #[error("Queue wait cancelled: service is stopping")]
    Cancelled,
    #[error("Queue display exceeds explicit entry/byte limits; no partial result")]
    DisplayLimit,
    #[error("Selected queue entry exceeds MAXLEN; entry preserved")]
    ReceiveLimit,
    #[error("Entry exceeds configured DTAQ MAXLEN; no mutation")]
    EntryLength,
    #[error("DTAQ MAXENTRIES reached; no mutation")]
    Full,
    #[error("DTAQ MAXBYTES reached; no mutation")]
    ByteFull,
    #[error("Queue Empty")]
    Empty,
    #[error("Storage Error: {0}")]
    Storage(#[from] StorageError),
}

enum DataQueueStorage {
    Sled { db: Db, tree: Tree },
    BerkeleyDb { db: BdbHandle },
}

pub struct DataQueue {
    pub name: String,
    pub backend: StorageBackend,
    path: std::path::PathBuf,
    storage: DataQueueStorage,
    key_length: Option<usize>,
    entry_maximum: Option<usize>,
    entry_capacity: Option<usize>,
    byte_capacity: Option<usize>,
    backend_attribute: Option<StorageBackend>,
    health: std::sync::Arc<std::sync::Mutex<bool>>,
    // Backend and health are destroyed before this original capability.
    lifetime: Option<crate::storage::ResourceLease>,
}

fn require_queue_authority(
    path: &Path,
    authority: crate::auth::L400Authority,
) -> Result<(), DtaqError> {
    match crate::auth::check_authority_for_identity(
        path,
        &crate::auth::L400Identity::from_env(),
        authority,
    ) {
        Ok(true) => Ok(()),
        Ok(false) => Err(DtaqError::Authority(path.display().to_string())),
        Err(error) => Err(DtaqError::Authority(error.to_string())),
    }
}

fn open_sled_dtaq(path: &Path) -> Result<DataQueueStorage, DtaqError> {
    let db = open_sled_db(path)?;
    let tree = db.open_tree("DTAQ")?;
    Ok(DataQueueStorage::Sled { db, tree })
}

fn open_bdb_dtaq(path: &Path, create: bool) -> Result<DataQueueStorage, DtaqError> {
    let db = BdbHandle::open(path, create)?;
    Ok(DataQueueStorage::BerkeleyDb { db })
}

fn decode_queue_key(raw: &[u8]) -> Result<u64, DtaqError> {
    Ok(u64::from_be_bytes(raw.try_into().map_err(|_| {
        DtaqError::InvalidType("invalid DTAQ key".to_string())
    })?))
}

pub fn crtdtaq(lib_path: &Path, name: &str) -> Result<DataQueue, DtaqError> {
    create_queue(lib_path, name, None, None, None, None)
}
pub fn crtdtaq_keyed(
    lib_path: &Path,
    name: &str,
    key_length: usize,
) -> Result<DataQueue, DtaqError> {
    if !(1..=256).contains(&key_length) {
        return Err(DtaqError::InvalidType(
            "Key length must be 1..256 bytes".into(),
        ));
    }
    create_queue(lib_path, name, Some(key_length), None, None, None)
}
/// Explicit immutable entry-length limit for a new sled FIFO or keyed queue.
/// Existing parameterless constructors retain their legacy behavior.
pub fn crtdtaq_bounded(
    lib_path: &Path,
    name: &str,
    key_length: Option<usize>,
    maximum: usize,
) -> Result<DataQueue, DtaqError> {
    create_queue(lib_path, name, key_length, Some(maximum), None, None)
}

/// Optional entry-length bound with an explicit immutable live-entry capacity.
pub fn crtdtaq_with_capacity(
    lib_path: &Path,
    name: &str,
    key_length: Option<usize>,
    entry_maximum: Option<usize>,
    maximum_entries: usize,
) -> Result<DataQueue, DtaqError> {
    create_queue(
        lib_path,
        name,
        key_length,
        entry_maximum,
        Some(maximum_entries),
        None,
    )
}

/// Explicit bounded entry count and aggregate live-payload byte capacity.
pub fn crtdtaq_with_byte_capacity(
    lib_path: &Path,
    name: &str,
    key_length: Option<usize>,
    entry_maximum: Option<usize>,
    maximum_entries: usize,
    maximum_bytes: usize,
) -> Result<DataQueue, DtaqError> {
    create_queue(
        lib_path,
        name,
        key_length,
        entry_maximum,
        Some(maximum_entries),
        Some(maximum_bytes),
    )
}

#[cfg(test)]
thread_local! {
    static AFTER_EMPTY: std::cell::RefCell<Option<Box<dyn FnOnce()>>> = const { std::cell::RefCell::new(None) };
    static AFTER_REGISTRATION: std::cell::RefCell<Option<Box<dyn FnOnce()>>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
pub(crate) fn with_registration_observer<T>(
    observer: impl FnOnce() + 'static,
    run: impl FnOnce() -> T,
) -> T {
    struct Restore(Option<Box<dyn FnOnce()>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            AFTER_REGISTRATION.with(|v| *v.borrow_mut() = self.0.take());
        }
    }
    let _restore = Restore(AFTER_REGISTRATION.with(|v| v.replace(Some(Box::new(observer)))));
    run()
}

#[cfg(test)]
pub(crate) fn with_empty_observer<T>(
    observer: impl FnOnce() + 'static,
    run: impl FnOnce() -> T,
) -> T {
    struct Restore(Option<Box<dyn FnOnce()>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            AFTER_EMPTY.with(|v| *v.borrow_mut() = self.0.take());
        }
    }
    let _restore = Restore(AFTER_EMPTY.with(|v| v.replace(Some(Box::new(observer)))));
    run()
}

#[cfg(test)]
fn observe_empty() {
    let observer = AFTER_EMPTY.with(|v| v.borrow_mut().take());
    if let Some(observer) = observer {
        observer();
    }
}

#[cfg(test)]
fn observe_registration() {
    let observer = AFTER_REGISTRATION.with(|v| v.borrow_mut().take());
    if let Some(observer) = observer {
        observer();
    }
}

fn create_queue(
    lib_path: &Path,
    name: &str,
    key_length: Option<usize>,
    entry_maximum: Option<usize>,
    entry_capacity: Option<usize>,
    byte_capacity: Option<usize>,
) -> Result<DataQueue, DtaqError> {
    limits::validate(entry_maximum)?;
    capacity::validate(entry_capacity)?;
    byte_capacity::validate(byte_capacity, entry_capacity)?;
    if key_length.is_some_and(|n| !(1..=256).contains(&n)) {
        return Err(DtaqError::InvalidType(
            "Key length must be 1..256 bytes".into(),
        ));
    }
    crate::object::validate_object_name(name)?;
    require_queue_authority(lib_path, crate::auth::L400Authority::Change)?;
    if get_objtype(lib_path)? != "*LIB" {
        return Err(DtaqError::InvalidType(
            "target library must be a *LIB".to_string(),
        ));
    }

    let target = lib_path.join(name);
    let reservation = crate::storage::reserve_resource(&target).map_err(StorageError::from)?;
    let target = reservation
        .as_ref()
        .map_or(target.clone(), |r| r.path().to_path_buf());
    if std::fs::symlink_metadata(&target).is_ok() {
        return Err(DtaqError::AlreadyExists);
    }

    if !validate_objtype("*DTAQ") {
        return Err(DtaqError::InvalidType("*DTAQ".to_string()));
    }

    let backend = default_storage_backend();
    if (key_length.is_some() || entry_maximum.is_some() || entry_capacity.is_some())
        && backend != StorageBackend::Sled
    {
        return Err(DtaqError::InvalidType(
            "Keyed or configured DTAQ limits require sled; no backend fallback".into(),
        ));
    }
    // Registration precedes cache acquisition, so close sees constructing as
    // well as fully open handles. No registry lock is held while opening sled.
    let health = keyed::health(&target)?;
    #[cfg(test)]
    observe_registration();
    let storage = match backend {
        StorageBackend::Sled => open_sled_dtaq(&target)?,
        StorageBackend::BerkeleyDb => open_bdb_dtaq(&target, true)?,
    };

    let lifetime = reservation
        .map(|r| r.bind(backend))
        .transpose()
        .map_err(StorageError::from)?;
    if let Some(bound) = &lifetime {
        bound.check(&target).map_err(StorageError::from)?;
    }

    if let Some(length) = key_length {
        write_u32_attr(&target, keyed::KEY_LENGTH, length as u32)?;
    }
    if let Some(maximum) = entry_maximum {
        write_u32_attr(&target, limits::ATTRIBUTE, maximum as u32)?;
    }
    if let Some(maximum) = entry_capacity {
        write_u32_attr(&target, capacity::ATTRIBUTE, maximum as u32)?;
    }
    if let Some(maximum) = byte_capacity {
        write_u32_attr(&target, byte_capacity::ATTRIBUTE, maximum as u32)?;
    }
    catalog_object(&target, "*DTAQ", Some("DTAQ"), Some("Data queue"))?;
    write_storage_backend(&target, backend)?;
    write_u32_attr(
        &target,
        L400_DATA_FORMAT_VERSION_ATTR,
        if key_length.is_some() {
            2
        } else {
            L400_DATA_FORMAT_VERSION
        },
    )?;

    if let Some(bound) = &lifetime {
        bound.check(&target).map_err(StorageError::from)?;
    }
    Ok(DataQueue {
        backend_attribute: Some(backend),
        lifetime,
        health,
        key_length,
        entry_maximum,
        entry_capacity,
        byte_capacity,
        path: target,
        name: name.to_string(),
        backend,
        storage,
    })
}

impl DataQueue {
    fn check_lifetime(&self) -> Result<(), DtaqError> {
        if let Some(bound) = &self.lifetime {
            bound.check(&self.path).map_err(StorageError::from)?;
            if bound.backend() != self.backend
                || read_storage_backend(&self.path)? != self.backend_attribute
                || get_objtype(&self.path)? != "*DTAQ"
            {
                return Err(DtaqError::InvalidType(
                    "DTAQ original backend/type changed".into(),
                ));
            }
        } else {
            crate::storage::ResourceLease::require_standalone_scope()
                .map_err(StorageError::from)?;
        }
        Ok(())
    }

    pub fn open(path: &Path) -> Result<Self, DtaqError> {
        let reservation = crate::storage::reserve_resource(path).map_err(StorageError::from)?;
        let canonical;
        let path = if let Some(bound) = &reservation {
            canonical = bound.path().to_path_buf();
            canonical.as_path()
        } else {
            path
        };
        if get_objtype(path)? != "*DTAQ" {
            return Err(DtaqError::InvalidType("expected *DTAQ".into()));
        }
        require_queue_authority(path, crate::auth::L400Authority::Use)?;
        let key_length = keyed::length(path)?;
        let entry_maximum = limits::read(path)?;
        let entry_capacity = capacity::read(path)?;
        let byte_capacity = byte_capacity::read(path, entry_capacity)?;
        let format = crate::storage::read_u32_attr(path, L400_DATA_FORMAT_VERSION_ATTR)?;
        if (key_length.is_some() && format != Some(2))
            || (key_length.is_none() && format.is_some_and(|v| v != L400_DATA_FORMAT_VERSION))
        {
            return Err(DtaqError::InvalidType(
                "Unsupported DTAQ storage layout; no reinterpretation".into(),
            ));
        }
        let backend_attribute = read_storage_backend(path)?;
        let backend = backend_attribute.unwrap_or(default_storage_backend());
        if (key_length.is_some() || entry_maximum.is_some() || entry_capacity.is_some())
            && backend != StorageBackend::Sled
        {
            return Err(DtaqError::InvalidType(
                "Keyed or configured DTAQ limits require sled; no backend fallback".into(),
            ));
        }
        let lifetime = reservation
            .map(|r| r.bind(backend))
            .transpose()
            .map_err(StorageError::from)?;
        let health = keyed::health(path)?;
        #[cfg(test)]
        observe_registration();
        let storage = match backend {
            StorageBackend::Sled => open_sled_dtaq(path)?,
            StorageBackend::BerkeleyDb => open_bdb_dtaq(path, false)?,
        };

        if let Some(bound) = &lifetime {
            bound.check(path).map_err(StorageError::from)?;
        }
        Ok(DataQueue {
            backend_attribute,
            lifetime,
            key_length,
            entry_maximum,
            entry_capacity,
            byte_capacity,
            health,
            path: path.to_path_buf(),
            name: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string(),
            backend,
            storage,
        })
    }

    pub fn snddtaq(&self, buffer: &[u8]) -> Result<(), DtaqError> {
        self.send_fifo(buffer)
    }

    pub fn rcvdtaq(&self, wait_time: i32) -> Result<Vec<u8>, DtaqError> {
        self.check_lifetime()?;
        if self.key_length.is_some() {
            return Err(DtaqError::InvalidType(
                "Keyed DTAQ requires an exact key".into(),
            ));
        }
        require_queue_authority(&self.path, crate::auth::L400Authority::Change)?;
        if wait_time < 0 {
            return Err(DtaqError::InvalidWait);
        }
        if wait_time == 0 {
            return self.try_pop_min();
        }

        let end_time = std::time::Instant::now() + std::time::Duration::from_secs(wait_time as u64);
        loop {
            match self.try_pop_min() {
                Ok(value) => return Ok(value),
                Err(DtaqError::Empty) => {
                    #[cfg(test)]
                    observe_empty();
                }
                Err(other) => return Err(other),
            }
            if std::time::Instant::now() >= end_time {
                return Err(DtaqError::Timeout);
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    fn try_pop_min(&self) -> Result<Vec<u8>, DtaqError> {
        self.pop_fifo(usize::MAX, false, |db, _entry| {
            db.flush()?;
            Ok(())
        })
        .map(|entry| entry.data)
    }

    pub fn read_all(&self) -> Result<Vec<(u64, Vec<u8>)>, DtaqError> {
        self.read_all_bounded(usize::MAX, usize::MAX)
    }

    /// Non-consuming bounded display. Limits reject the whole snapshot; they
    /// never drop/truncate entries or acknowledge delivery.
    pub fn read_all_bounded(
        &self,
        entries: usize,
        bytes: usize,
    ) -> Result<Vec<(u64, Vec<u8>)>, DtaqError> {
        if self.key_length.is_some() {
            return Err(DtaqError::InvalidType(
                "Keyed DTAQ display requires an exact key".into(),
            ));
        }
        require_queue_authority(&self.path, crate::auth::L400Authority::Use)?;
        let _guard = self.queue_guard()?;
        let mut result = Vec::new();
        let mut total = 0usize;
        let mut push = |key: &[u8], value: &[u8]| -> Result<(), DtaqError> {
            self.check_entry_length(value.len())?;
            total = total
                .checked_add(value.len())
                .filter(|n| *n <= bytes)
                .ok_or(DtaqError::DisplayLimit)?;
            if result.len() >= entries {
                return Err(DtaqError::DisplayLimit);
            }
            result.push((decode_queue_key(key)?, value.to_vec()));
            Ok(())
        };
        match &self.storage {
            DataQueueStorage::Sled { tree, .. } => {
                for item in tree.iter() {
                    let (key, value) = item?;
                    push(&key, &value)?;
                }
            }
            DataQueueStorage::BerkeleyDb { db } => {
                // The optional backend provides a materialized read; limits
                // bound the returned view, not its internal allocation.
                for (key, value) in db.read_all()? {
                    push(&key, &value)?;
                }
            }
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::create_library;

    #[test]
    fn dtaq_round_trip_and_read_all() {
        let root = tempfile::tempdir().expect("Could not create temporary directory");
        let lib = create_library(root.path(), "QUSRSYS").expect("create_library failed");
        let dtaq = crtdtaq(&lib, "QEZJOBLOG").expect("crtdtaq failed");

        dtaq.snddtaq(b"MSG1").expect("snddtaq failed");
        dtaq.snddtaq(b"MSG2").expect("snddtaq failed");

        let messages = dtaq.read_all().expect("read_all failed");
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].1, b"MSG1");
        assert_eq!(messages[1].1, b"MSG2");

        let received = dtaq.rcvdtaq(0).expect("rcvdtaq failed");
        assert_eq!(received, b"MSG1");
        assert_eq!(dtaq.read_all().expect("read_all failed").len(), 1);
    }

    #[test]
    fn cancelled_receive_leaves_queued_data_untouched() {
        let root = tempfile::tempdir().unwrap();
        let library = create_library(root.path(), "QGPL").unwrap();
        let queue = crtdtaq(&library, "CANCEL").unwrap();
        queue.snddtaq(b"preserved").unwrap();
        let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        crate::cancellation::scope(flag, || {
            assert!(matches!(queue.rcvdtaq(30), Err(DtaqError::Cancelled)));
            assert!(matches!(queue.rcvdtaq(0), Err(DtaqError::Cancelled)));
        });
        assert_eq!(queue.rcvdtaq(0).unwrap(), b"preserved");
    }

    #[test]
    fn waiting_receive_observes_cross_thread_cancellation_without_consuming() {
        let root = tempfile::tempdir().unwrap();
        let library = create_library(root.path(), "QGPL").unwrap();
        let queue = std::sync::Arc::new(crtdtaq(&library, "WAITCANCEL").unwrap());
        let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let (result_tx, result_rx) = std::sync::mpsc::channel();
        let receiver = queue.clone();
        let cancellation = flag.clone();
        let thread = std::thread::spawn(move || {
            crate::cancellation::scope(cancellation, || {
                started_tx.send(()).unwrap();
                result_tx.send(receiver.rcvdtaq(30)).unwrap();
            });
        });
        started_rx.recv().unwrap();
        assert!(matches!(
            result_rx.recv_timeout(std::time::Duration::from_millis(50)),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        ));
        // The queue is empty, so neither scheduling order can consume data.
        flag.store(true, std::sync::atomic::Ordering::Release);
        let result = result_rx.recv_timeout(std::time::Duration::from_secs(2));
        thread.join().unwrap();
        assert!(matches!(result.unwrap(), Err(DtaqError::Cancelled)));
        queue.snddtaq(b"after cancellation").unwrap();
        assert_eq!(queue.rcvdtaq(0).unwrap(), b"after cancellation");
        assert!(matches!(queue.rcvdtaq(0), Err(DtaqError::Empty)));
    }

    #[test]
    fn timed_out_receive_does_not_reserve_the_next_message() {
        let root = tempfile::tempdir().unwrap();
        let library = create_library(root.path(), "QGPL").unwrap();
        let queue = crtdtaq(&library, "TIMEOUT").unwrap();
        assert!(matches!(queue.rcvdtaq(1), Err(DtaqError::Timeout)));
        queue.snddtaq(b"next").unwrap();
        assert_eq!(queue.rcvdtaq(0).unwrap(), b"next");
        assert!(matches!(queue.rcvdtaq(0), Err(DtaqError::Empty)));
    }

    #[test]
    fn crtdtaq_writes_data_format_version() {
        let root = tempfile::tempdir().expect("Could not create temporary directory");
        let lib = create_library(root.path(), "QUSRSYS").expect("create_library failed");
        crtdtaq(&lib, "DQ1").expect("crtdtaq failed");
        let version = crate::storage::read_u32_attr(
            &lib.join("DQ1"),
            crate::storage::L400_DATA_FORMAT_VERSION_ATTR,
        )
        .expect("version attr");
        assert_eq!(version, Some(crate::storage::L400_DATA_FORMAT_VERSION));
    }
    #[test]
    fn invalid_wait_and_revoked_authority_do_not_consume_messages() {
        let root = tempfile::tempdir().unwrap();
        let library = create_library(root.path(), "QGPL").unwrap();
        let queue = crtdtaq(&library, "REQUESTS").unwrap();
        queue.snddtaq(b"pending").unwrap();
        assert!(matches!(queue.rcvdtaq(-1), Err(DtaqError::InvalidWait)));
        assert_eq!(queue.read_all().unwrap().len(), 1);
        crate::auth::grant_object_authority(
            &queue.path,
            &crate::identity::current_profile(),
            crate::auth::L400Authority::Use,
        )
        .unwrap();
        // Ownership is implicit *ALL; exercise revocation as a non-owner.
        xattr::set(&queue.path, crate::object::L400_OWNER_ATTR, b"OTHEROWNER").unwrap();
        assert!(queue.rcvdtaq(0).is_err());
        assert!(queue.snddtaq(b"denied").is_err());
        assert_eq!(queue.read_all().unwrap()[0].1, b"pending");
    }
    #[test]
    fn bounded_display_preserves_binary_fifo_and_never_consumes_on_limit() {
        let root = tempfile::tempdir().unwrap();
        let library = create_library(root.path(), "QGPL").unwrap();
        let queue = crtdtaq(&library, "BOUNDED").unwrap();
        queue.snddtaq(b"\0\n\xff").unwrap();
        queue.snddtaq(b"next").unwrap();
        for (entries, bytes) in [(0, 7), (1, 7), (2, 6)] {
            assert!(matches!(
                queue.read_all_bounded(entries, bytes),
                Err(DtaqError::DisplayLimit)
            ));
            assert_eq!(queue.read_all().unwrap().len(), 2);
        }
        let rows = queue.read_all_bounded(2, 7).unwrap();
        assert_eq!(rows[0].1, b"\0\n\xff");
        assert!(rows[0].0 < rows[1].0);
        assert_eq!(queue.rcvdtaq(0).unwrap(), b"\0\n\xff");
        assert_eq!(queue.rcvdtaq(0).unwrap(), b"next");
        assert!(queue.read_all_bounded(0, 0).unwrap().is_empty());
    }
}
