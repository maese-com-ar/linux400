//! A complete bounded library. Members use the existing component codecs.
//! The operator supplies the digest of the entire envelope, never paths or SQL.
use super::*;
use crate::{
    data::transfer::{FileSet, MAX_FILES},
    dtaq::backup::online as queues,
    service::Session,
};
use std::{collections::BTreeSet, os::unix::fs::DirBuilderExt, sync::RwLockWriteGuard};

mod application;
mod intent;
pub(in crate::service) use intent::{pending, reconcile};

pub(super) const MAGIC: &[u8] = b"L400-LIBRARY-1\n";
pub(super) const MAX_SIZE: u64 = 96 * 1024 * 1024;
const AREA: u8 = 1;
const QUEUE: u8 = 2;
const SQL: u8 = 3;
const APPLICATION: u8 = 4;
pub(super) const APPLICATION_MAGIC: &[u8] = b"L400-LIBRARY-2\n";

fn check_name(name: &str) -> io::Result<()> {
    crate::object::validate_object_name(name).map_err(bad)?;
    if name.len() > 10 || name.to_ascii_uppercase() != name {
        return Err(bad("Expected a canonical object name"));
    }
    Ok(())
}

fn inventory(session: &Session, lib: &str) -> io::Result<BTreeMap<String, (u8, Vec<u8>)>> {
    let mut members = BTreeMap::new();
    for child in fs::read_dir(session.context.root.join(lib))? {
        let child = child?;
        let name = child
            .file_name()
            .into_string()
            .map_err(|_| bad("Invalid member"))?;
        check_name(&name)?;
        let path = child.path();
        let kind = child.file_type()?;
        let tag = match xattr::get(&path, "user.l400.objtype")?.as_deref() {
            Some(b"*DTAARA") if kind.is_file() => AREA,
            Some(b"*DTAQ") if kind.is_dir() => QUEUE,
            Some(b"*CMD" | b"*MENU" | b"*PGM" | b"*MODULE" | b"*SRVPGM") if kind.is_file() => {
                APPLICATION
            }
            Some(b"*FILE") if kind.is_file() || kind.is_dir() => APPLICATION,
            _ => return Err(bad("Unsupported library member")),
        };
        commands::require_all(session, &path)?;
        let object_id = xattr::get(&path, crate::object::L400_ID_ATTR)?
            .ok_or_else(|| bad("Missing library member identity"))?;
        if members.len() == MAX_FILES || members.insert(name, (tag, object_id)).is_some() {
            return Err(bad("Library capacity exceeded or duplicate member"));
        }
    }
    Ok(members)
}

fn append(output: &mut Vec<u8>, tag: u8, bytes: &[u8]) -> io::Result<()> {
    if bytes.is_empty() || bytes.len() + output.len() + 5 > MAX_SIZE as usize {
        return Err(bad("Invalid component size or library capacity exceeded"));
    }
    output.push(tag);
    output.extend((bytes.len() as u32).to_be_bytes());
    output.extend(bytes);
    Ok(())
}

fn next(input: &mut &[u8]) -> io::Result<(u8, Vec<u8>)> {
    let Some((&tag, tail)) = input.split_first() else {
        return Err(bad("Missing component tag"));
    };
    let Some((length, tail)) = tail.split_first_chunk::<4>() else {
        return Err(bad("Truncated component length"));
    };
    let limit = match tag {
        AREA => LIMIT,
        QUEUE => 66 * 1024 * 1024,
        SQL => files::MAX_SIZE,
        APPLICATION => application::LIMIT,
        _ => return Err(bad("Invalid library component")),
    };
    let len = u32::from_be_bytes(*length) as usize;
    if len == 0 || len as u64 > limit || len > tail.len() {
        return Err(bad("Truncated or oversized library component"));
    }
    *input = &tail[len..];
    Ok((tag, tail[..len].to_vec()))
}

fn receipt(
    lib: &str,
    members: usize,
    files: Option<&FileSet>,
    sha256: String,
) -> commands::Receipt {
    let count = files.map_or(0, |f| f.files.len());
    let rows: usize = files
        .into_iter()
        .flat_map(|s| &s.files)
        .map(|f| f.rows.len())
        .sum();
    commands::Receipt {
        object: lib.into(),
        kind: "*LIB",
        description: format!("{members} objects, {count} files, {rows} rows"),
        sha256,
    }
}

fn selection(entries: &[CatalogEntry], files: &FileSet) -> io::Result<()> {
    // One program may share a name with a database file. All other overlaps
    // remain invalid, including file formats and source projects.
    let mut members = BTreeSet::new();
    for item in entries.iter().skip(1) {
        if item.attributes.get("user.l400.objtype").map(Vec::as_slice) != Some(b"*PGM") {
            members.insert(qualified(&item.path)?.1);
        }
    }
    if files.selected.is_some()
        || files.files.len() + entries.len().saturating_sub(1) > MAX_FILES
        || files
            .files
            .iter()
            .any(|file| members.contains(file.name.as_str()))
    {
        return Err(bad("Incomplete, oversized or overlapping selection"));
    }
    Ok(())
}

pub(super) fn capture(
    session: &Session,
    lib: &str,
    path: &Path,
    exclusive: &RwLockWriteGuard<'_, ()>,
    guard: impl Fn() -> io::Result<()>,
) -> io::Result<commands::Receipt> {
    let root = &session.context.root;
    let library = files::library(root, lib, None, true)?;
    let members = inventory(session, lib)?;
    if members.is_empty() {
        return files::capture(session, lib, None, path, guard);
    }
    let job = session
        .database
        .as_ref()
        .ok_or_else(|| bad("No configured database"))?;
    let parent = path.parent().ok_or_else(|| bad("No save directory"))?;
    let dir = private_dir(parent)?;
    let temp = crate::component_backup::private_stage()
        .prefix(".capture-")
        .tempdir_in(parent)?;
    let application = members.values().any(|(tag, _)| *tag == APPLICATION);
    let mut bytes = if application {
        APPLICATION_MAGIC
    } else {
        MAGIC
    }
    .to_vec();
    let mut app_digests = BTreeMap::new();
    for (name, (tag, _)) in &members {
        let target = format!("{lib}/{name}");
        let part = temp.path().join("component");
        guard()?;
        match *tag {
            AREA => {
                capture_locked(root, &target, &part)?;
            }
            QUEUE => {
                queues::capture(root, &target, &part, exclusive, &guard)?;
            }
            APPLICATION => {
                let data = application::capture(root, &library, name)?;
                app_digests.insert(name.clone(), digest(&data));
                append(&mut bytes, *tag, &data)?;
                continue;
            }
            _ => return Err(bad("Unknown component")),
        }
        append(&mut bytes, *tag, &fs::read(&part)?)?;
        fs::remove_file(part)?;
    }
    let files = if let Some(snapshot) = job.save_library(lib).map_err(bad)? {
        if snapshot.files.len() + members.len() > MAX_FILES {
            return Err(bad("Too many library members"));
        }
        let (package, data) = files::encode(library.clone(), None, snapshot)?;
        append(&mut bytes, SQL, &data)?;
        Some(package)
    } else {
        None
    };
    if application {
        // Validate the complete envelope, including mixed namespace collisions,
        // before returning a receipt. Each component has its own bounded decoder.
        let verified = Staged::decode(parent, &bytes, false, exclusive)?;
        if verified.library != library || verified.names.len() != members.len() {
            return Err(bad(
                "Application inventory differs from the saved generation",
            ));
        }
        for (name, expected) in app_digests {
            guard()?;
            if digest(&application::capture(root, &library, &name)?) != expected {
                return Err(bad("Application member changed before publication"));
            }
        }
    } else if files.as_ref().is_some_and(|package| {
        package
            .snapshot
            .files
            .iter()
            .any(|f| members.contains_key(&f.name))
    }) {
        return Err(bad("Overlapping library selection"));
    }
    let mut staged = tempfile::NamedTempFile::new_in(parent)?;
    staged
        .as_file()
        .set_permissions(fs::Permissions::from_mode(0o600))?;
    staged.write_all(&bytes)?;
    staged.as_file().sync_all()?;
    if let Some(package) = &files {
        package.verify_domain(false)?;
    }
    if library != files::library(root, lib, None, true)? || inventory(session, lib)? != members {
        return Err(bad("Library changed during capture"));
    }
    guard()?;
    same_dir(&dir, parent)?;
    staged.persist_noclobber(path).map_err(bad)?;
    dir.sync_all()?;
    Ok(receipt(
        lib,
        members.len(),
        files.as_ref().map(|s| &s.snapshot),
        digest(&bytes),
    ))
}

pub(super) struct Staged {
    root: tempfile::TempDir,
    library: CatalogEntry,
    entries: Vec<CatalogEntry>,
    ids: BTreeMap<Vec<u8>, Option<String>>,
    names: BTreeSet<String>,
    files: Option<files::Save>,
}

impl Staged {
    fn new(parent: &Path, library: &CatalogEntry) -> io::Result<Self> {
        check_name(&library.path)?;
        if matches!(library.path.as_str(), "QTEMP" | "QSYS" | "QUSRSYS")
            || !library.directory
            || library.mode != 0o700
            || library
                .attributes
                .get("user.l400.objtype")
                .map(Vec::as_slice)
                != Some(b"*LIB")
        {
            return Err(bad("Expected a private permanent library"));
        }
        let root = crate::component_backup::private_stage()
            .prefix(".validate-")
            .tempdir_in(parent)?;
        let lib = root.path().join(&library.path);
        fs::DirBuilder::new().mode(0o700).create(&lib)?;
        let file = private_dir(&lib)?;
        set_attrs(&file, library)?;
        file.sync_all()?;
        Ok(Self {
            root,
            library: library.clone(),
            entries: vec![library.clone()],
            ids: BTreeMap::from([(id(library)?, Some(library.path.clone()))]),
            names: BTreeSet::new(),
            files: None,
        })
    }

    fn register<'a>(
        out: &'a mut Option<Self>,
        parent: &Path,
        entries: &[CatalogEntry],
    ) -> io::Result<&'a Self> {
        let [lib, item] = entries else {
            return Err(bad("Expected a component and a library"));
        };
        if out.is_none() {
            *out = Some(Self::new(parent, lib)?);
        }
        let stage = out.as_mut().ok_or_else(|| bad("Missing library"))?;
        let (owner, name) = qualified(&item.path)?;
        check_name(name)?;
        if stage.library != *lib
            || owner != lib.path
            || stage.names.len() >= MAX_FILES
            || stage.names.last().is_some_and(|old| old.as_str() >= name)
            || stage.ids.insert(id(item)?, None).is_some()
        {
            return Err(bad("Library, order or identity mismatch"));
        }
        stage.names.insert(name.into());
        stage.entries.push(item.clone());
        Ok(stage)
    }

    pub(super) fn decode(
        parent: &Path,
        bytes: &[u8],
        revalidate: bool,
        exclusive: &RwLockWriteGuard<'_, ()>,
    ) -> io::Result<Self> {
        let application = bytes.starts_with(APPLICATION_MAGIC);
        let mut remaining = bytes
            .strip_prefix(if application {
                APPLICATION_MAGIC
            } else {
                MAGIC
            })
            .ok_or_else(|| bad("Bad library header"))?;
        let mut out = None;
        let mut found_application = false;
        while !remaining.is_empty() {
            let (tag, data) = next(&mut remaining)?;
            match tag {
                AREA => {
                    let package = decode(&data, revalidate)?;
                    let stage = Self::register(&mut out, parent, &package.catalog)?;
                    restore_locked(stage.root.path(), package, digest(&data), false, |_| Ok(()))?;
                }
                QUEUE => {
                    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
                    temp.as_file()
                        .set_permissions(fs::Permissions::from_mode(0o600))?;
                    temp.write_all(&data)?;
                    temp.flush()?;
                    let queue = queues::Selected::open(
                        temp.path(),
                        &digest(&data),
                        exclusive,
                        revalidate,
                        |_, _, _| Ok(()),
                    )?;
                    let stage = Self::register(&mut out, parent, queue.catalog())?;
                    queue.restore(stage.root.path(), || Ok(()))?;
                }
                APPLICATION if application => {
                    let (app, payload) = application::Application::decode(&data, revalidate)?;
                    let stage = Self::register(&mut out, parent, &app.catalog)?;
                    app.stage(stage.root.path(), payload)?;
                    found_application = true;
                }
                SQL if remaining.is_empty() => {
                    let stage = out
                        .as_mut()
                        .ok_or_else(|| bad("Expected filesystem members first"))?;
                    let package = files::Save::decode(&data, revalidate, None)?;
                    if package.library != stage.library {
                        return Err(bad("Different library in file snapshot"));
                    }
                    selection(&stage.entries, &package.snapshot)?;
                    stage.files = Some(package);
                }
                _ => return Err(bad("Unexpected library member")),
            }
        }
        if found_application != application {
            return Err(bad("Missing application component"));
        }
        let stage = out.ok_or_else(|| bad("Empty library envelope"))?;
        if application {
            application::verify_bindings(stage.root.path(), &stage.entries)?;
        }
        Ok(stage)
    }

    pub(super) fn receipt(&self, sha256: String) -> commands::Receipt {
        receipt(
            &self.library.path,
            self.names.len(),
            self.files.as_ref().map(|s| &s.snapshot),
            sha256,
        )
    }

    pub(super) fn restore(
        self,
        session: &Session,
        revalidate: bool,
        guard: impl Fn() -> io::Result<()>,
    ) -> io::Result<()> {
        let root = &session.context.root;
        let destination = &self.library.path;
        let job = session
            .database
            .as_ref()
            .ok_or_else(|| bad("No configured database"))?;
        let check = || {
            guard()?;
            commands::require_all(session, &root.join(destination))?;
            if self.library != files::library(root, destination, None, false)? {
                return Err(bad("Library identity changed"));
            }
            if let Some(package) = &self.files {
                package.verify_domain(revalidate)?;
            }
            crate::component_backup::require_unique_catalog_ids(&private_dir(root)?, &self.ids)
        };
        check()?;
        let empty = FileSet {
            library: destination.clone(),
            selected: None,
            files: Vec::new(),
        };
        let snapshot = self.files.as_ref().map_or(&empty, |s| &s.snapshot);
        let accounts = intent::Accounts::capture(&self.entries, snapshot)?;
        let plan = intent::Plan::inspect(root, self.root.path(), destination)?;
        job.restore_library(snapshot, &check, &|tx| {
            check()?;
            plan.prepare(root, self.root.path(), tx, &accounts)
        })
        .map_err(bad)?;
        intent::finish(root, Some(&plan), |_| Ok(true))
    }
}
