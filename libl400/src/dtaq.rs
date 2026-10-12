mod keyed;
use crate::bdb_native::{BdbError, BdbHandle};
use crate::object::{ObjectError, catalog_object};
use crate::storage::{
    L400_DATA_FORMAT_VERSION, L400_DATA_FORMAT_VERSION_ATTR, StorageBackend, StorageError,
    default_storage_backend, open_sled_db, read_storage_backend, write_storage_backend,
    write_u32_attr,
};
use crate::zfs::{ZfsError, get_objtype, validate_objtype};
pub use keyed::{KeyOrder, KeyedEntry};
use sled::{Db, Tree};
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
    keyed_health: std::sync::Arc<std::sync::Mutex<bool>>,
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
    create_queue(lib_path, name, None)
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
    create_queue(lib_path, name, Some(key_length))
}
fn create_queue(
    lib_path: &Path,
    name: &str,
    key_length: Option<usize>,
) -> Result<DataQueue, DtaqError> {
    crate::object::validate_object_name(name)?;
    require_queue_authority(lib_path, crate::auth::L400Authority::Change)?;
    if get_objtype(lib_path)? != "*LIB" {
        return Err(DtaqError::InvalidType(
            "target library must be a *LIB".to_string(),
        ));
    }

    let target = lib_path.join(name);
    if std::fs::symlink_metadata(&target).is_ok() {
        return Err(DtaqError::AlreadyExists);
    }

    if !validate_objtype("*DTAQ") {
        return Err(DtaqError::InvalidType("*DTAQ".to_string()));
    }

    let backend = default_storage_backend();
    if key_length.is_some() && backend != StorageBackend::Sled {
        return Err(DtaqError::InvalidType(
            "Keyed DTAQ requires sled; no backend fallback".into(),
        ));
    }
    let storage = match backend {
        StorageBackend::Sled => open_sled_dtaq(&target)?,
        StorageBackend::BerkeleyDb => open_bdb_dtaq(&target, true)?,
    };

    if let Some(length) = key_length {
        write_u32_attr(&target, keyed::KEY_LENGTH, length as u32)?;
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

    Ok(DataQueue {
        keyed_health: keyed::health(&target),
        key_length,
        path: target,
        name: name.to_string(),
        backend,
        storage,
    })
}

impl DataQueue {
    pub fn open(path: &Path) -> Result<Self, DtaqError> {
        if get_objtype(path)? != "*DTAQ" {
            return Err(DtaqError::InvalidType("expected *DTAQ".into()));
        }
        require_queue_authority(path, crate::auth::L400Authority::Use)?;
        let key_length = keyed::length(path)?;
        let format = crate::storage::read_u32_attr(path, L400_DATA_FORMAT_VERSION_ATTR)?;
        if (key_length.is_some() && format != Some(2))
            || (key_length.is_none() && format.is_some_and(|v| v != L400_DATA_FORMAT_VERSION))
        {
            return Err(DtaqError::InvalidType(
                "Unsupported DTAQ storage layout; no reinterpretation".into(),
            ));
        }
        let backend = read_storage_backend(path)?.unwrap_or(default_storage_backend());
        if key_length.is_some() && backend != StorageBackend::Sled {
            return Err(DtaqError::InvalidType(
                "Keyed DTAQ requires sled; no backend fallback".into(),
            ));
        }
        let storage = match backend {
            StorageBackend::Sled => open_sled_dtaq(path)?,
            StorageBackend::BerkeleyDb => open_bdb_dtaq(path, false)?,
        };

        Ok(DataQueue {
            key_length,
            keyed_health: keyed::health(path),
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
        if self.key_length.is_some() {
            return Err(DtaqError::InvalidType(
                "Keyed DTAQ requires an exact key".into(),
            ));
        }
        require_queue_authority(&self.path, crate::auth::L400Authority::Change)?;
        match &self.storage {
            DataQueueStorage::Sled { db, tree } => {
                let id = db.generate_id()?;
                tree.insert(id.to_be_bytes(), buffer)?;
                db.flush()?;
            }
            DataQueueStorage::BerkeleyDb { db } => {
                let next_id = match db.last_key()? {
                    Some(raw) => decode_queue_key(&raw)? + 1,
                    None => 1,
                };
                db.put(&next_id.to_be_bytes(), buffer)?;
            }
        }
        Ok(())
    }

    pub fn rcvdtaq(&self, wait_time: i32) -> Result<Vec<u8>, DtaqError> {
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
                Err(DtaqError::Empty) => {}
                Err(other) => return Err(other),
            }
            if std::time::Instant::now() >= end_time {
                return Err(DtaqError::Timeout);
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    fn try_pop_min(&self) -> Result<Vec<u8>, DtaqError> {
        if crate::cancellation::requested() {
            return Err(DtaqError::Cancelled);
        }
        match &self.storage {
            DataQueueStorage::Sled { db, tree } => match tree.pop_min()? {
                Some((_k, v)) => {
                    db.flush()?;
                    Ok(v.to_vec())
                }
                None => Err(DtaqError::Empty),
            },
            DataQueueStorage::BerkeleyDb { db } => match db.pop_first()? {
                Some(value) => Ok(value),
                None => Err(DtaqError::Empty),
            },
        }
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
        let mut result = Vec::new();
        let mut total = 0usize;
        let mut push = |key: &[u8], value: &[u8]| -> Result<(), DtaqError> {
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
        let root = tempfile::tempdir().expect("No se pudo crear directorio temporal");
        let lib = create_library(root.path(), "QUSRSYS").expect("create_library falló");
        let dtaq = crtdtaq(&lib, "QEZJOBLOG").expect("crtdtaq falló");

        dtaq.snddtaq(b"MSG1").expect("snddtaq falló");
        dtaq.snddtaq(b"MSG2").expect("snddtaq falló");

        let messages = dtaq.read_all().expect("read_all falló");
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].1, b"MSG1");
        assert_eq!(messages[1].1, b"MSG2");

        let received = dtaq.rcvdtaq(0).expect("rcvdtaq falló");
        assert_eq!(received, b"MSG1");
        assert_eq!(dtaq.read_all().expect("read_all falló").len(), 1);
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
        let root = tempfile::tempdir().expect("No se pudo crear directorio temporal");
        let lib = create_library(root.path(), "QUSRSYS").expect("create_library falló");
        crtdtaq(&lib, "DQ1").expect("crtdtaq falló");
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
