//! One PF or the PostgreSQL PF/LF portion of one library. No SQL or
//! filesystem paths from the save are executed.
use super::*;
use crate::{data::transfer::FileSet, service::Session};

pub(super) const MAX_SIZE: u64 = 32 * 1024 * 1024;
pub(super) const MAGIC: &[u8] = b"L400-FILES-1\n";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Save {
    platform: String,
    pub(super) library: CatalogEntry,
    library_domain: Identity,
    profiles: ProfileBindings,
    file_domain: Identity,
    pub(super) snapshot: FileSet,
}

pub(super) fn file_domain(snapshot: &FileSet) -> io::Result<Identity> {
    let (users, groups) = snapshot.subjects();
    crate::postgres::backup::identity(&users, &groups).map_err(bad)
}

pub(super) fn library(
    root: &Path,
    lib: &str,
    selected: Option<&str>,
    combined: bool,
) -> io::Result<CatalogEntry> {
    crate::object::validate_object_name(lib).map_err(bad)?;
    let dir = root.join(lib);
    let pinned = private_dir(&dir)?;
    let record = entry(&pinned, lib.into(), true)?;
    id(&record)?;
    if record
        .attributes
        .get("user.l400.objtype")
        .map(Vec::as_slice)
        != Some(b"*LIB")
    {
        return Err(bad("Expected library"));
    }
    let grants = crate::auth::get_object_authorities(&dir).map_err(bad)?;
    for (key, value) in crate::auth::authority_attributes(&dir, &grants).map_err(bad)? {
        if record.attributes.get(&key) != Some(&value) {
            return Err(bad("Unexpected library authority projection"));
        }
    }
    if let Some(file) = selected {
        crate::object::validate_object_name(file).map_err(bad)?;
        absent(&dir.join(file))?;
    } else if !combined && fs::read_dir(&dir)?.next().is_some() {
        return Err(bad(
            "A complete data library cannot omit filesystem objects",
        ));
    }
    same_dir(&pinned, &dir)?;
    Ok(record)
}

impl Save {
    pub(super) fn object(&self) -> String {
        let lib = &self.snapshot.library;
        match &self.snapshot.selected {
            Some(name) => format!("{lib}/{name}"),
            None => lib.clone(),
        }
    }

    pub(super) fn receipt(&self, hash: String) -> commands::Receipt {
        let count = self.snapshot.files.len();
        let rows: usize = self.snapshot.files.iter().map(|f| f.rows.len()).sum();
        commands::Receipt {
            object: self.object(),
            kind: if self.snapshot.selected.is_some() {
                "*FILE"
            } else {
                "*LIB"
            },
            description: format!("{count} files, {rows} rows"),
            sha256: hash,
        }
    }

    pub(super) fn verify_domain(&self, revalidate: bool) -> io::Result<()> {
        let (identity, profiles) = observed_identity(std::slice::from_ref(&self.library), &[])?;
        if self.platform != platform()
            || self.library.path != self.snapshot.library
            || self.profiles != profiles
            || !self.library_domain.matches_for_save(&identity, revalidate)
            || !self
                .file_domain
                .matches_for_save(&file_domain(&self.snapshot)?, revalidate)
        {
            return Err(bad("Different platform, library or account mapping"));
        }
        Ok(())
    }

    fn matches_library(&self, root: &Path) -> io::Result<()> {
        let lib = &self.snapshot.library;
        if self.library != library(root, lib, self.snapshot.selected.as_deref(), false)? {
            return Err(bad("Data library changed"));
        }
        crate::component_backup::require_unique_catalog_ids(
            &private_dir(root)?,
            &BTreeMap::from([(id(&self.library)?, Some(lib.clone()))]),
        )
    }

    pub(super) fn decode(
        bytes: &[u8],
        revalidate: bool,
        mapping: Option<&remap::Mapping>,
    ) -> io::Result<Self> {
        let data = bytes
            .strip_prefix(MAGIC)
            .ok_or_else(|| bad("Missing file header"))?;
        let mut package: Self = serde_json::from_slice(data).map_err(bad)?;
        if serde_json::to_vec(&package).map_err(bad)? != data {
            return Err(bad("File save encoding differs"));
        }
        if let Some(mapping) = mapping {
            mapping.files(
                &package.library,
                &mut package.file_domain,
                &mut package.snapshot,
            )?;
        }
        package.snapshot.validate().map_err(bad)?;
        package.verify_domain(revalidate)?;
        Ok(package)
    }

    pub(super) fn restore(
        &self,
        session: &Session,
        revalidate: bool,
        guard: impl Fn() -> io::Result<()>,
    ) -> io::Result<()> {
        let check = || {
            guard()?;
            self.verify_domain(revalidate)?;
            self.matches_library(&session.context.root)
        };
        check()?;
        let job = session
            .database
            .as_ref()
            .ok_or_else(|| bad("No configured database"))?;
        job.restore_files(&self.snapshot, &check).map_err(bad)
    }
}

pub(super) fn encode(
    library: CatalogEntry,
    selected: Option<&str>,
    snapshot: FileSet,
) -> io::Result<(Save, Vec<u8>)> {
    let lib = &library.path;
    let (library_domain, profiles) = observed_identity(std::slice::from_ref(&library), &[])?;
    if snapshot.library != *lib || snapshot.selected.as_deref() != selected {
        return Err(bad("Provider returned a different selection"));
    }
    snapshot.validate().map_err(bad)?;
    let package = Save {
        platform: platform(),
        library,
        library_domain,
        profiles,
        file_domain: file_domain(&snapshot)?,
        snapshot,
    };
    let mut bytes = MAGIC.to_vec();
    serde_json::to_writer(&mut bytes, &package).map_err(bad)?;
    if bytes.len() as u64 > MAX_SIZE {
        return Err(bad("Data library exceeds save capacity"));
    }
    Ok((package, bytes))
}

pub(super) fn capture(
    session: &Session,
    lib: &str,
    selected: Option<&str>,
    path: &Path,
    guard: impl Fn() -> io::Result<()>,
) -> io::Result<commands::Receipt> {
    let root = &session.context.root;
    let library = library(root, lib, selected, false)?;
    let job = session
        .database
        .as_ref()
        .ok_or_else(|| bad("No configured database"))?;
    let snapshot = job.save_files(lib, selected).map_err(bad)?;
    let (package, bytes) = encode(library, selected, snapshot)?;
    let parent = path.parent().ok_or_else(|| bad("Save directory missing"))?;
    let dir = private_dir(parent)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    tmp.as_file()
        .set_permissions(fs::Permissions::from_mode(0o600))?;
    tmp.write_all(&bytes)?;
    tmp.as_file().sync_all()?;
    guard()?;
    package.verify_domain(false)?;
    package.matches_library(root)?;
    same_dir(&dir, parent)?;
    tmp.persist_noclobber(path).map_err(bad)?;
    dir.sync_all()?;
    Ok(package.receipt(digest(&bytes)))
}
