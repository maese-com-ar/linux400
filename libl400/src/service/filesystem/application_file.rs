//! The service holds the catalog write guard through selection and removal.
//! A source file is a directory. Only an empty one can be removed here.
use super::{Action, ID_ATTR, Identity, commit, invalid, relative, resolve, sync_directory};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Removal {
    pub(super) path: PathBuf,
    library: Identity,
    identity: Identity,
    object_id: String,
    attribute: String,
}

impl Removal {
    fn check(&self, root: &Path, missing_ok: bool) -> io::Result<Option<PathBuf>> {
        let path = resolve(root, &self.path)?;
        let lib = path.parent().ok_or_else(|| invalid("Missing library"))?;
        if lib.parent() != Some(root) || lib == root.join("QSYS") {
            return Err(invalid("Expected an application library"));
        }
        for part in self.path.iter() {
            let name = part
                .to_str()
                .ok_or_else(|| invalid("Invalid object name"))?;
            crate::object::validate_object_name(name).map_err(invalid)?;
        }
        self.library.check(lib)?;
        if self.library.device != self.identity.device
            || xattr::get(lib, crate::zfs::L400_OBJTYPE_ATTR)?.as_deref() != Some(b"*LIB")
        {
            return Err(invalid(
                "Expected a file on the original library filesystem",
            ));
        }
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if missing_ok && error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        self.identity.check(&path)?;
        if self.object_id.len() != 32
            || !self.object_id.bytes().all(|c| c.is_ascii_hexdigit())
            || xattr::get(&path, ID_ATTR)?.as_deref() != Some(self.object_id.as_bytes())
            || xattr::get(&path, crate::zfs::L400_OBJTYPE_ATTR)?.as_deref() != Some(b"*FILE")
            || xattr::get(&path, crate::object::L400_OBJATTR_ATTR)?.as_deref()
                != Some(self.attribute.as_bytes())
            || xattr::get(&path, crate::auth::L400_AUTH_LIST_ATTR)?.is_some()
        {
            return Err(invalid("Application file identity or binding changed"));
        }
        match self.attribute.as_str() {
            "SRC" if metadata.is_dir() => {
                if fs::read_dir(&path)?.next().transpose()?.is_some() {
                    return Err(invalid(
                        "Source file is not empty. Review and remove each member with DLTMBR",
                    ));
                }
            }
            "PRTF" | "DSPF" | "BNDDIR" | "SRVPKG" | "SRVIMG" | "SRVRES3"
                if metadata.is_file() && metadata.nlink() == 1 => {}
            _ => return Err(invalid("Unsupported application file or additional links")),
        }
        Ok(Some(path))
    }

    pub(super) fn apply(&self, root: &Path) -> io::Result<()> {
        if let Some(path) = self.check(root, true)? {
            if self.attribute == "SRC" {
                // A new entry after the check must stop deletion.
                fs::remove_dir(path)?;
            } else {
                fs::remove_file(path)?;
            }
        }
        let target = root.join(&self.path);
        sync_directory(target.parent().ok_or_else(|| invalid("Missing library"))?)
    }
}

pub(crate) fn remove_application_file(
    root: &Path,
    path: &Path,
    object_id: &str,
    attribute: &str,
) -> io::Result<()> {
    let file = Removal {
        path: relative(root, path)?,
        library: Identity::read(path.parent().ok_or_else(|| invalid("Missing library"))?)?,
        identity: Identity::read(path)?,
        object_id: object_id.into(),
        attribute: attribute.into(),
    };
    file.check(root, false)?;
    commit(root, "DLTOBJ", vec![Action::RemoveApplicationFile { file }])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::catalog_object;
    use std::os::unix::fs::symlink;

    fn fixture(attribute: &str) -> (tempfile::TempDir, PathBuf, Removal) {
        let root = tempfile::tempdir().unwrap();
        let lib = root.path().join("APP");
        fs::create_dir(&lib).unwrap();
        catalog_object(&lib, "*LIB", Some("LIB"), None).unwrap();
        let path = lib.join("DATA");
        if attribute == "SRC" {
            fs::create_dir(&path).unwrap();
        } else {
            fs::write(&path, "data").unwrap();
        }
        catalog_object(&path, "*FILE", Some(attribute), None).unwrap();
        let file = Removal {
            path: PathBuf::from("APP/DATA"),
            library: Identity::read(&lib).unwrap(),
            identity: Identity::read(&path).unwrap(),
            object_id: super::super::object_id(&path).unwrap(),
            attribute: attribute.into(),
        };
        (root, path, file)
    }

    #[test]
    fn source_removal_never_recurses_and_does_not_remove_a_new_generation() {
        let (root, path, file) = fixture("SRC");
        file.check(root.path(), false).unwrap();
        let unseen = path.join(".unknown");
        fs::write(&unseen, "preserve").unwrap();
        assert!(file.apply(root.path()).is_err());
        assert_eq!(fs::read(&unseen).unwrap(), b"preserve");
        fs::remove_file(unseen).unwrap();
        file.apply(root.path()).unwrap();
        file.apply(root.path()).unwrap();
        fs::create_dir(&path).unwrap();
        catalog_object(&path, "*FILE", Some("SRC"), None).unwrap();
        assert!(file.apply(root.path()).is_err());
        assert!(path.is_dir());
    }

    #[test]
    fn format_removal_rejects_links_changed_bindings_and_parent_replacement() {
        let (root, path, file) = fixture("DSPF");
        let alias = root.path().join("alias");
        fs::hard_link(&path, &alias).unwrap();
        assert!(file.apply(root.path()).is_err());
        fs::remove_file(&alias).unwrap();
        fs::rename(&path, &alias).unwrap();
        symlink(&alias, &path).unwrap();
        assert!(file.apply(root.path()).is_err());
        fs::remove_file(&path).unwrap();
        fs::rename(&alias, &path).unwrap();
        let binding = crate::auth::L400_AUTH_LIST_ATTR;
        xattr::set(&path, binding, b"list").unwrap();
        assert!(file.apply(root.path()).is_err());
        xattr::remove(&path, binding).unwrap();
        file.check(root.path(), false).unwrap();
        let lib = path.parent().unwrap();
        fs::rename(lib, &alias).unwrap();
        fs::create_dir(lib).unwrap();
        catalog_object(lib, "*LIB", Some("LIB"), None).unwrap();
        fs::rename(alias.join("DATA"), &path).unwrap();
        assert!(file.apply(root.path()).is_err());
        assert_eq!(fs::read(path).unwrap(), b"data");
    }

    #[test]
    fn physical_files_and_changed_formats_never_enter_this_lifecycle() {
        let (root, path, mut file) = fixture("PF");
        assert!(file.apply(root.path()).is_err());
        catalog_object(&path, "*FILE", Some("PRTF"), None).unwrap();
        file.attribute = "DSPF".into();
        assert!(file.apply(root.path()).is_err());
        file.attribute = "PRTF".into();
        file.apply(root.path()).unwrap();
        assert!(!path.exists());
    }
}
