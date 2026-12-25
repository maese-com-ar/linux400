//! Optional, single-owner native Btree handle. Vendor constants and DB
//! layouts stay behind the shim built with the matching SDK.
use super::{BdbError, BdbRecord};
use std::ffi::{CString, c_char, c_int, c_uint, c_void};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::ptr;

#[repr(i32)]
enum Position {
    First = 0,
    Next = 1,
    Last = 2,
}

#[repr(C)]
struct Db {
    _private: [u8; 0],
}

#[repr(C)]
struct Dbc {
    _private: [u8; 0],
}

unsafe extern "C" {
    fn l400_bdb_open(path: *const c_char, create: c_int, out_db: *mut *mut Db) -> c_int;
    fn l400_bdb_missing(status: c_int) -> c_int;
    fn l400_bdb_matches(db: *mut Db, held: c_int) -> c_int;
    fn l400_bdb_close(db: *mut Db) -> c_int;
    fn l400_bdb_put(
        db: *mut Db,
        key: *const c_void,
        key_len: c_uint,
        data: *const c_void,
        data_len: c_uint,
    ) -> c_int;
    fn l400_bdb_get(
        db: *mut Db,
        key: *const c_void,
        key_len: c_uint,
        out_data: *mut *mut c_void,
        out_len: *mut c_uint,
    ) -> c_int;
    fn l400_bdb_del(db: *mut Db, key: *const c_void, key_len: c_uint) -> c_int;
    fn l400_bdb_cursor_open(db: *mut Db, out_cursor: *mut *mut Dbc) -> c_int;
    fn l400_bdb_cursor_get(
        cursor: *mut Dbc,
        out_key: *mut *mut c_void,
        out_key_len: *mut c_uint,
        out_data: *mut *mut c_void,
        out_data_len: *mut c_uint,
        position: Position,
    ) -> c_int;
    fn l400_bdb_cursor_close(cursor: *mut Dbc) -> c_int;
    fn l400_bdb_free(ptr: *mut c_void);
}

fn check(status: c_int) -> Result<(), BdbError> {
    if status == 0 {
        Ok(())
    } else if unsafe { l400_bdb_missing(status) } != 0 {
        Err(BdbError::NotFound)
    } else {
        Err(BdbError::DbCode(status))
    }
}

fn length(n: usize) -> Result<c_uint, BdbError> {
    c_uint::try_from(n).map_err(|_| BdbError::InvalidLength)
}

// The shim asks the library for DB_DBT_MALLOC buffers and only transfers
// them on success. Always free both fields even if the other one is invalid.
#[derive(Default)]
struct Buffer {
    data: *mut c_void,
    size: c_uint,
}
impl Buffer {
    fn copy(&self) -> Result<Vec<u8>, BdbError> {
        if self.size == 0 {
            return Ok(Vec::new());
        }
        if self.data.is_null() || self.size as usize > isize::MAX as usize {
            return Err(BdbError::InvalidLength);
        }
        // SAFETY: The successful DB read supplied size bytes owned until Drop.
        Ok(
            unsafe { std::slice::from_raw_parts(self.data.cast::<u8>(), self.size as usize) }
                .to_vec(),
        )
    }
}
impl Drop for Buffer {
    fn drop(&mut self) {
        unsafe { l400_bdb_free(self.data) };
    }
}

struct Cursor<'a> {
    raw: *mut Dbc,
    _owner: &'a Tree,
}
impl Cursor<'_> {
    fn at(&mut self, position: Position) -> Result<Option<BdbRecord>, BdbError> {
        let mut key = Buffer::default();
        let mut data = Buffer::default();
        let status = unsafe {
            l400_bdb_cursor_get(
                self.raw,
                &mut key.data,
                &mut key.size,
                &mut data.data,
                &mut data.size,
                position,
            )
        };
        match check(status) {
            Ok(()) => Ok(Some((key.copy()?, data.copy()?))),
            Err(BdbError::NotFound) => Ok(None),
            Err(other) => Err(other),
        }
    }

    fn close(mut self) -> Result<(), BdbError> {
        let raw = std::mem::replace(&mut self.raw, ptr::null_mut());
        check(unsafe { l400_bdb_cursor_close(raw) })
    }
}
impl Drop for Cursor<'_> {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe { l400_bdb_cursor_close(self.raw) };
        }
    }
}

// SAFETY: open_tree always requests DB_THREAD, including the read-only
// fallback. DB_VERSION is checked at compile and open time. The owner is
// movable, never shared directly. Cursors are confined to the calling
// thread under the same mutex and destroyed before it can be released.
struct Tree {
    raw: *mut Db,
}
unsafe impl Send for Tree {}

mod handles;
pub struct BdbHandle(std::sync::Arc<handles::Owner>);

impl BdbHandle {
    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Tree>, BdbError> {
        self.0.tree.lock().map_err(|_| BdbError::Poisoned)
    }

    pub fn put(&self, key: &[u8], value: &[u8]) -> Result<(), BdbError> {
        self.lock()?.put(key, value)
    }

    pub fn get(&self, key: &[u8]) -> Result<Vec<u8>, BdbError> {
        self.lock()?.get(key)
    }

    pub fn delete(&self, key: &[u8]) -> Result<(), BdbError> {
        self.lock()?.delete(key)
    }

    pub fn read_all(&self) -> Result<Vec<BdbRecord>, BdbError> {
        self.lock()?.read_all()
    }

    pub fn last_key(&self) -> Result<Option<Vec<u8>>, BdbError> {
        self.lock()?.last_key()
    }

    pub fn pop_first(&self) -> Result<Option<Vec<u8>>, BdbError> {
        // Retain exclusive access through selection, close and deletion.
        self.lock()?.pop_first()
    }
}

impl Tree {
    fn put(&self, key: &[u8], value: &[u8]) -> Result<(), BdbError> {
        check(unsafe {
            l400_bdb_put(
                self.raw,
                key.as_ptr().cast(),
                length(key.len())?,
                value.as_ptr().cast(),
                length(value.len())?,
            )
        })
    }

    fn get(&self, key: &[u8]) -> Result<Vec<u8>, BdbError> {
        let mut data = Buffer::default();
        check(unsafe {
            l400_bdb_get(
                self.raw,
                key.as_ptr().cast(),
                length(key.len())?,
                &mut data.data,
                &mut data.size,
            )
        })?;
        data.copy()
    }

    fn delete(&self, key: &[u8]) -> Result<(), BdbError> {
        check(unsafe { l400_bdb_del(self.raw, key.as_ptr().cast(), length(key.len())?) })
    }

    fn cursor(&self) -> Result<Cursor<'_>, BdbError> {
        let mut raw = ptr::null_mut();
        check(unsafe { l400_bdb_cursor_open(self.raw, &mut raw) })?;
        Ok(Cursor { raw, _owner: self })
    }

    fn read_all(&self) -> Result<Vec<BdbRecord>, BdbError> {
        let mut cursor = self.cursor()?;
        let mut rows = Vec::new();
        let mut position = Position::First;
        while let Some(row) = cursor.at(position)? {
            rows.push(row);
            position = Position::Next;
        }
        cursor.close()?;
        Ok(rows)
    }

    fn last_key(&self) -> Result<Option<Vec<u8>>, BdbError> {
        let mut cursor = self.cursor()?;
        let last = cursor.at(Position::Last)?;
        cursor.close()?;
        Ok(last.map(|(key, _)| key))
    }

    fn pop_first(&self) -> Result<Option<Vec<u8>>, BdbError> {
        let mut cursor = self.cursor()?;
        let first = cursor.at(Position::First)?;
        cursor.close()?;
        let Some((key, data)) = first else {
            return Ok(None);
        };
        self.delete(&key)?;
        Ok(Some(data))
    }
}
impl Drop for Tree {
    fn drop(&mut self) {
        unsafe { l400_bdb_close(self.raw) };
    }
}

#[cfg(test)]
mod tests;
