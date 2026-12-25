use super::*;
use crate::service::service_program::{Reader, stamp};
use std::{
    fs,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
};
use xattr::FileExt;
#[derive(Clone)]
pub(super) struct Pin {
    pub root: PathBuf,
    pub namespace: (u64, u64),
    pub identity: L400Identity,
    pub reference: &'static str,
    pub object_id: String,
    pub artifact: Vec<u8>,
    library: (u64, u64),
}
impl Pin {
    pub fn capture(
        root: &Path,
        identity: &L400Identity,
        reference: &'static str,
        expected: &[u8],
    ) -> Result<Self, Error> {
        if !root.is_absolute() || root.canonicalize()? != root {
            return Err(Error::OwnerChanged);
        }
        let reader = Reader { root, identity };
        let path = reader.path(reference)?;
        let file = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
            .open(&path)?;
        let before = file.metadata()?;
        let id = file
            .get_xattr(crate::object::L400_ID_ATTR)?
            .ok_or(Error::Invalid("Real catalog OBJID required"))?;
        let bytes = reader.capture(&path, "*SRVPGM", super::super::SERVICE_ATTRIBUTE)?;
        let directory = crate::service::service_program::directory(root)?;
        let lib =
            crate::service::service_program::directory(path.parent().ok_or(Error::OwnerChanged)?)?;
        let rb = directory.metadata()?;
        let lb = lib.metadata()?;
        if bytes != expected
            || stamp(&before) != stamp(&file.metadata()?)
            || stamp(&before) != stamp(&fs::symlink_metadata(&path)?)
            || file.get_xattr(crate::object::L400_ID_ATTR)?.as_deref() != Some(id.as_slice())
        {
            return Err(Error::VersionChanged);
        }
        let object_id =
            String::from_utf8(id).map_err(|_| Error::Invalid("Canonical OBJID text required"))?;
        Ok(Self {
            root: root.into(),
            namespace: (rb.dev(), rb.ino()),
            library: (lb.dev(), lb.ino()),
            identity: identity.clone(),
            reference,
            object_id,
            artifact: bytes,
        })
    }
    pub fn verify(&self) -> Result<(), Error> {
        let fresh = Self::capture(&self.root, &self.identity, self.reference, &self.artifact)?;
        if fresh.namespace != self.namespace
            || fresh.library != self.library
            || fresh.object_id != self.object_id
        {
            return Err(Error::VersionChanged);
        }
        Ok(())
    }
}
