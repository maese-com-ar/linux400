#[cfg(not(feature = "berkeleydb"))]
use std::path::Path;
use thiserror::Error;

type BdbRecord = (Vec<u8>, Vec<u8>);

#[derive(Error, Debug)]
pub enum BdbError {
    #[cfg(feature = "berkeleydb")]
    #[error("invalid path for Berkeley DB")]
    InvalidPath,
    #[cfg(feature = "berkeleydb")]
    #[error("Berkeley DB payload exceeds native length or has no storage")]
    InvalidLength,
    #[cfg(feature = "berkeleydb")]
    #[error("Berkeley DB error code {0}")]
    DbCode(i32),
    #[cfg(feature = "berkeleydb")]
    #[error("Berkeley DB operation interrupted; reopen and inspect before retrying")]
    Poisoned,
    #[cfg(feature = "berkeleydb")]
    #[error("Berkeley DB resource error: {0}")]
    Resource(#[from] std::io::Error),
    #[cfg(feature = "berkeleydb")]
    #[error("Berkeley DB has another owner or an incompatible open mode")]
    Owner,
    #[error("record not found")]
    NotFound,
    #[cfg(not(feature = "berkeleydb"))]
    #[error("Berkeley DB backend is not supported in this build")]
    UnsupportedBuild,
}

#[cfg(feature = "berkeleydb")]
mod native;
#[cfg(feature = "berkeleydb")]
pub use native::BdbHandle;

#[cfg(not(feature = "berkeleydb"))]
pub struct BdbHandle;

#[cfg(not(feature = "berkeleydb"))]
impl BdbHandle {
    pub fn open(_path: &Path, _create: bool) -> Result<Self, BdbError> {
        Err(BdbError::UnsupportedBuild)
    }

    pub fn put(&self, _key: &[u8], _value: &[u8]) -> Result<(), BdbError> {
        let _ = self;
        Err(BdbError::UnsupportedBuild)
    }

    pub fn get(&self, _key: &[u8]) -> Result<Vec<u8>, BdbError> {
        let _ = self;
        Err(BdbError::UnsupportedBuild)
    }

    pub fn delete(&self, _key: &[u8]) -> Result<(), BdbError> {
        let _ = self;
        Err(BdbError::UnsupportedBuild)
    }

    pub fn read_all(&self) -> Result<Vec<BdbRecord>, BdbError> {
        let _ = self;
        Err(BdbError::UnsupportedBuild)
    }

    pub fn last_key(&self) -> Result<Option<Vec<u8>>, BdbError> {
        let _ = self;
        Err(BdbError::UnsupportedBuild)
    }

    pub fn pop_first(&self) -> Result<Option<Vec<u8>>, BdbError> {
        let _ = self;
        Err(BdbError::UnsupportedBuild)
    }
}
