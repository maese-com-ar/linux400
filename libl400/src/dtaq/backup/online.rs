//! Selective saves in the authenticated service. The service owns the root
//! lease. Keep its exclusive catalog guard through every publication step.
//! A pending queue operation, unhealthy handle or busy sled file blocks a save.
use super::{
    CatalogEntry, File, Identity, Loaded, MAGIC, Manifest, OpenOptions, Path, ProfileBindings,
    Summary, capture_locked, invalid, load_with, observed_identity, private_dir, restore_locked,
    verify_loaded,
};
use crate::{auth, component_backup};
use std::{
    collections::BTreeMap,
    io::{self, Read},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    sync::RwLockWriteGuard,
};
use xattr::FileExt;

pub(crate) struct Selected<'a> {
    _guard: &'a RwLockWriteGuard<'a, ()>,
    loaded: Loaded,
}

fn saved_catalog(manifest: &Manifest) -> io::Result<()> {
    // Reject linked authorities, non-catalog attributes and malformed
    // projections before materializing a physical queue in the live library.
    let operator =
        crate::identity::account_identity(unsafe { libc::geteuid() }, unsafe { libc::getegid() })?;
    for entry in &manifest.catalog {
        if entry.uid != operator.uid
            || entry.gid != unsafe { libc::getegid() }
            || entry.mode & 0o022 != 0
            || entry.attributes.contains_key(auth::L400_AUTH_LIST_ATTR)
            || entry
                .attributes
                .keys()
                .any(|key| !key.starts_with("user.l400."))
        {
            return Err(invalid("Expected private service-owned queue metadata"));
        }
        let temp = component_backup::private_stage()
            .prefix(".dtaq-auth-")
            .tempdir()?;
        let file = private_dir(temp.path())?;
        for (name, value) in &entry.attributes {
            file.set_xattr(name, value)?;
        }
        let grants = auth::get_object_authorities(temp.path()).map_err(invalid)?;
        for (name, value) in auth::authority_attributes(temp.path(), &grants).map_err(invalid)? {
            if file.get_xattr(&name)?.as_ref() != Some(&value) {
                return Err(invalid("Queue authority projection differs"));
            }
        }
        if !auth::check_authority_for_identity(temp.path(), &operator, auth::L400Authority::All)
            .map_err(invalid)?
        {
            return Err(invalid("Current service owner requires *ALL"));
        }
    }
    Ok(())
}

fn unique(root: &File, manifest: &Manifest, restoring: bool) -> io::Result<()> {
    let mut ids = BTreeMap::new();
    for entry in &manifest.catalog {
        let id = entry
            .attributes
            .get(crate::object::L400_ID_ATTR)
            .ok_or_else(|| invalid("Missing library or queue identity"))?;
        let path = (!restoring || entry.path != manifest.queue).then(|| entry.path.clone());
        if id.len() != 32
            || !id
                .iter()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
            || ids.insert(id.clone(), path).is_some()
        {
            return Err(invalid("Invalid or duplicate library/queue identity"));
        }
    }
    component_backup::require_unique_catalog_ids(root, &ids)
}

pub(crate) fn capture(
    root: &Path,
    target: &str,
    path: &Path,
    _guard: &RwLockWriteGuard<'_, ()>,
    recheck: impl FnOnce() -> io::Result<()>,
) -> io::Result<Summary> {
    capture_locked(root, target, path, |root, manifest| {
        saved_catalog(manifest)?;
        unique(root, manifest, false)?;
        recheck()
    })
}

/// Only a routing hint. The selected decoder always checks the original pin
/// and its own canonical envelope on its own open descriptor.
pub(crate) fn is_queue(path: &Path) -> io::Result<bool> {
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file()
        || meta.nlink() != 1
        || meta.mode() & 0o7777 != 0o600
        || meta.uid() != unsafe { libc::geteuid() }
    {
        return Err(invalid("Expected a private service save file"));
    }
    let mut header = [0; MAGIC.len()];
    file.read_exact(&mut header)?;
    Ok(&header == MAGIC)
}

impl<'a> Selected<'a> {
    pub(crate) fn open(
        path: &Path,
        pin: &str,
        guard: &'a RwLockWriteGuard<'a, ()>,
        revalidate: bool,
        map: impl FnOnce(&mut [CatalogEntry], &mut Identity, &mut ProfileBindings) -> io::Result<()>,
    ) -> io::Result<Self> {
        let loaded = load_with(path, pin, |manifest| {
            map(
                &mut manifest.catalog,
                &mut manifest.identity,
                &mut manifest.profile_bindings,
            )?;
            if revalidate {
                let (live, _) = observed_identity(&manifest.catalog, &[])?;
                if !manifest.identity.matches_for_save(&live, true) {
                    return Err(invalid("Queue identity mapping changed"));
                }
                manifest.identity = live;
            }
            Ok(())
        })?;
        if loaded.file.metadata()?.mode() & 0o7777 != 0o600 {
            return Err(invalid("Expected a private service save file"));
        }
        saved_catalog(&loaded.manifest)?;
        Ok(Self {
            _guard: guard,
            loaded,
        })
    }

    pub(crate) fn catalog(&self) -> &[CatalogEntry] {
        &self.loaded.manifest.catalog
    }

    pub(crate) fn target(&self) -> &str {
        &self.loaded.manifest.queue
    }

    pub(crate) fn verify(self) -> io::Result<Summary> {
        verify_loaded(self.loaded)
    }

    pub(crate) fn restore(
        self,
        root: &Path,
        recheck: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<Summary> {
        restore_locked(
            root,
            self.loaded,
            false,
            |_| Ok(()),
            |root, manifest| {
                unique(root, manifest, true)?;
                recheck()
            },
        )
    }
}
