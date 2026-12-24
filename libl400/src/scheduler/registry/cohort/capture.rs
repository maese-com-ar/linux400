//! Explicit read-only source capture. The snapshot is data, not Approval,
//! authenticated runtime admission or a proof that a live source is quiescent.
use super::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, OpenOptions},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};
use xattr::FileExt;
const MAX_BYTES: usize = 16 * 1024 * 1024;
#[derive(Default)]
pub(crate) struct Limits {
    bytes: usize,
    metadata: usize,
    entries: usize,
}
impl Limits {
    pub(crate) fn remaining(&self) -> usize {
        MAX_BYTES - self.bytes
    }
    pub(crate) fn add(&mut self, o: &Observed) -> io::Result<()> {
        self.bytes = self
            .bytes
            .checked_add(o.bytes.len())
            .ok_or_else(|| invalid("Capture bytes overflow"))?;
        self.metadata = self
            .metadata
            .checked_add(
                o.metadata
                    .attributes
                    .iter()
                    .map(|(k, v)| k.len() + v.len())
                    .sum::<usize>(),
            )
            .ok_or_else(|| invalid("Capture metadata overflow"))?;
        self.entries += 1;
        if self.bytes > MAX_BYTES || self.metadata > 65536 || self.entries > 4096 {
            return Err(invalid(
                "Complete capture cumulative capacity exceeded; no truncation",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Metadata {
    pub device: u64,
    pub inode: u64,
    pub uid: u32,
    pub gid: u32,
    pub mode: u32,
    pub length: u64,
    pub links: u64,
    pub modified: (i64, i64),
    pub changed: (i64, i64),
    pub attributes: BTreeMap<String, Vec<u8>>,
    pub sha256: Option<String>,
}
impl Metadata {
    fn from(m: &fs::Metadata) -> Self {
        Self {
            device: m.dev(),
            inode: m.ino(),
            uid: m.uid(),
            gid: m.gid(),
            mode: m.mode(),
            length: m.len(),
            links: m.nlink(),
            modified: (m.mtime(), m.mtime_nsec()),
            changed: (m.ctime(), m.ctime_nsec()),
            attributes: BTreeMap::new(),
            sha256: None,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Observed {
    pub(crate) metadata: Metadata,
    pub(crate) bytes: Vec<u8>,
}
impl Observed {
    fn observe(path: &Path, directory: bool, limit: u64) -> io::Result<Self> {
        let f = OpenOptions::new()
            .read(true)
            .custom_flags(
                libc::O_NOFOLLOW
                    | libc::O_NONBLOCK
                    | libc::O_CLOEXEC
                    | if directory { libc::O_DIRECTORY } else { 0 },
            )
            .open(path)?;
        let m = f.metadata()?;
        if m.uid() != unsafe { libc::geteuid() }
            || (directory && !m.is_dir())
            || (!directory
                && (!m.is_file() || m.nlink() != 1 || m.mode() & 0o077 != 0 || m.len() > limit))
        {
            return Err(invalid("Unsafe or oversized source capture entry"));
        }
        let before = Metadata::from(&m);
        let mut attributes = BTreeMap::new();
        let mut size = 0usize;
        for name in f.list_xattr()? {
            if !name.as_encoded_bytes().starts_with(b"user.l400.") {
                continue;
            }
            let name = name.to_str().ok_or_else(|| {
                invalid("Non-UTF8 Linux/400 attribute cannot be silently omitted")
            })?;
            let value = f
                .get_xattr(name)?
                .ok_or_else(|| invalid("Source attribute disappeared"))?;
            size = size
                .checked_add(name.len() + value.len())
                .ok_or_else(|| invalid("Source metadata overflow"))?;
            if size > 65536 {
                return Err(invalid("Source metadata capacity exceeded"));
            }
            attributes.insert(name.into(), value);
        }
        let bytes = if directory {
            Vec::new()
        } else {
            crate::persistence::read_bounded(&f, limit)?
        };
        if Metadata::from(&f.metadata()?) != before
            || Metadata::from(&fs::symlink_metadata(path)?) != before
        {
            return Err(invalid("Source changed during capture"));
        }
        let mut metadata = before;
        if directory {
            metadata.device = crate::persistence::bound_device(&f)?;
        }
        metadata.attributes = attributes;
        if !directory {
            metadata.sha256 = Some(crate::spool::digest(&bytes));
        }
        Ok(Self { metadata, bytes })
    }
    pub(crate) fn file(path: &Path, limit: u64) -> io::Result<Self> {
        Self::observe(path, false, limit)
    }
    fn directory(path: &Path) -> io::Result<Self> {
        Self::observe(path, true, 0)
    }
    pub(crate) fn attribute(&self, name: &str) -> io::Result<&[u8]> {
        self.metadata
            .attributes
            .get(name)
            .map(Vec::as_slice)
            .ok_or_else(|| invalid("Required source attribute missing"))
    }
}
/// Original metadata is retained as evidence/data only. No API applies these
/// attributes as grants, changes ownership or creates an installed object.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inventory {
    pub root: PathBuf,
    pub entries: BTreeMap<String, Metadata>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Archive {
    pub(crate) inventory: Inventory,
    pub(crate) blobs: BTreeMap<String, Vec<u8>>,
}
impl Archive {
    pub(crate) fn validate(&self, candidate: &Candidate) -> io::Result<()> {
        if self.inventory.entries.len() > 4096
            || !self.inventory.root.is_absolute()
            || self.inventory.root.components().any(|c| {
                !matches!(
                    c,
                    std::path::Component::RootDir | std::path::Component::Normal(_)
                )
            })
        {
            return Err(invalid("Invalid source inventory root/capacity"));
        }
        let mut expected = BTreeMap::<String, (&str, Option<&[u8]>, Option<&str>)>::new();
        for key in ["root", "scheduler", "logs"] {
            expected.insert(key.into(), ("DIR", None, None));
        }
        let definitions: Vec<catalog::Definition> = serde_json::from_str(
            candidate
                .catalog
                .as_deref()
                .ok_or_else(|| invalid("Source capture requires explicit catalog closure"))?,
        )
        .map_err(invalid)?;
        for d in &definitions {
            let kind = match d.kind {
                catalog::Kind::Class => "*CLS",
                catalog::Kind::Jobd => "*JOBD",
                catalog::Kind::Routing => "*RTGE",
            };
            expected.insert(
                format!("catalog/{}", d.reference.spec),
                (kind, Some(d.payload.as_bytes()), Some(&d.reference.id)),
            );
        }
        let registry = Registry::read(candidate.scheduler.as_bytes())?;
        for (name, id, kind) in registry
            .snapshot()
            .catalog_subsystems
            .iter()
            .map(|(n, id)| (n, id, "*SBSD"))
            .chain(
                registry
                    .snapshot()
                    .catalog_queues
                    .iter()
                    .map(|(n, b)| (n, &b.queue_id, "*JOBQ")),
            )
        {
            expected.insert(format!("catalog/{name}"), (kind, None, Some(id)));
        }
        let libraries = expected
            .keys()
            .filter_map(|n| {
                n.strip_prefix("catalog/")
                    .and_then(|s| s.split_once('/'))
                    .map(|(l, _)| l.to_string())
            })
            .collect::<BTreeSet<_>>();
        for lib in libraries {
            expected.insert(format!("library/{lib}"), ("*LIB", None, None));
        }
        let mut external = BTreeMap::new();
        let mut used = BTreeSet::new();
        let mut total = 0usize;
        for (name, metadata) in &self.inventory.entries {
            if metadata.uid
                != self
                    .inventory
                    .entries
                    .get("root")
                    .ok_or_else(|| invalid("Missing source root"))?
                    .uid
                || metadata.attributes.iter().any(|(k, v)| {
                    !k.starts_with("user.l400.")
                        || k.len() > 255
                        || k.as_bytes().contains(&0)
                        || k.len() + v.len() > 65536
                })
                || metadata.modified.1 < 0
                || metadata.modified.1 >= 1_000_000_000
                || metadata.changed.1 < 0
                || metadata.changed.1 >= 1_000_000_000
            {
                return Err(invalid("Invalid captured metadata"));
            }
            let content = match &metadata.sha256 {
                Some(hash) => {
                    if metadata.mode & libc::S_IFMT != libc::S_IFREG
                        || metadata.mode & 0o077 != 0
                        || metadata.links != 1
                    {
                        return Err(invalid("Invalid captured file metadata"));
                    }
                    let b = self
                        .blobs
                        .get(hash)
                        .ok_or_else(|| invalid("Missing captured source bytes"))?;
                    if crate::spool::digest(b) != *hash || b.len() as u64 != metadata.length {
                        return Err(invalid("Captured source digest/length differs"));
                    }
                    total = total
                        .checked_add(b.len())
                        .ok_or_else(|| invalid("Source bytes overflow"))?;
                    if total > MAX_BYTES {
                        return Err(invalid(
                            "Source capture byte capacity exceeded; no truncation",
                        ));
                    }
                    used.insert(hash);
                    Some(b.as_slice())
                }
                None => {
                    if metadata.mode & libc::S_IFMT != libc::S_IFDIR {
                        return Err(invalid("Invalid captured directory metadata"));
                    }
                    None
                }
            };
            if let Some(filename) = name.strip_prefix("external/") {
                external.insert(
                    filename.to_string(),
                    content
                        .ok_or_else(|| invalid("External source must be a file"))?
                        .to_vec(),
                );
            } else {
                let (kind, bytes, id) = expected
                    .remove(name)
                    .ok_or_else(|| invalid("Unexpected source inventory entry"))?;
                if matches!(kind, "DIR" | "*LIB") != content.is_none() {
                    return Err(invalid(
                        "Source entry differs from required directory/file kind",
                    ));
                }
                if (metadata.mode & libc::S_IFMT == libc::S_IFDIR) != content.is_none() {
                    return Err(invalid("Captured source type differs"));
                }
                if kind == "DIR"
                    && metadata.mode & (if name == "root" { 0o022 } else { 0o077 }) != 0
                {
                    return Err(invalid(
                        "Source root not owner-controlled or scheduler/logs not private",
                    ));
                }
                if kind != "DIR"
                    && metadata
                        .attributes
                        .get("user.l400.objtype")
                        .map(Vec::as_slice)
                        != Some(kind.as_bytes())
                {
                    return Err(invalid("Captured catalog type differs"));
                }
                if bytes.is_some_and(|b| Some(b) != content)
                    || id.is_some_and(|id| {
                        metadata
                            .attributes
                            .get(crate::object::L400_ID_ATTR)
                            .map(Vec::as_slice)
                            != Some(id.as_bytes())
                    })
                {
                    return Err(invalid("Captured catalog payload or identity differs"));
                }
            }
        }
        if !expected.is_empty() || used.len() != self.blobs.len() {
            return Err(invalid(
                "Incomplete source inventory or unreferenced source blobs",
            ));
        }
        let directory = &self.inventory.entries["scheduler"];
        if candidate.directory.domain != self.inventory.root.join(".scheduler")
            || candidate.directory.device != directory.device
            || candidate.directory.inode != directory.inode
        {
            return Err(invalid("Source scheduler directory binding differs"));
        }
        candidate.validate_external_batch_files(&external)
    }
}
/// Complete bounded capture of the batch definition/queue/subsystem catalog
/// and external batch log directory. No locks/services are created or activated.
pub struct Capture {
    pub(crate) candidate: Candidate,
    pub(crate) archive: Archive,
    root: PathBuf,
    input: Input,
}
impl Capture {
    pub fn from_root(root: &Path, input: Input) -> io::Result<Self> {
        let first = Self::collect(root, &input)?;
        let second = Self::collect(root, &input)?;
        if first.archive != second.archive || first.candidate.catalog != second.candidate.catalog {
            return Err(invalid("Source set changed during complete capture"));
        }
        Ok(second)
    }
    fn collect(root: &Path, input: &Input) -> io::Result<Self> {
        let before = Candidate::convert(input.clone())?;
        let identity = crate::identity::account_identity(unsafe { libc::geteuid() }, unsafe {
            libc::getegid()
        })?;
        let registry = Registry::read(before.scheduler.as_bytes())?;
        let mut observed = BTreeMap::new();
        let mut limits = Limits::default();
        for (name, path) in [
            ("root", root.to_path_buf()),
            ("scheduler", root.join(".scheduler")),
            ("logs", root.join(".scheduler/logs")),
        ] {
            let directory = Observed::directory(&path)?;
            if directory.metadata.mode & (if name == "root" { 0o022 } else { 0o077 }) != 0 {
                return Err(invalid(
                    "Owner-controlled root and private scheduler/logs required",
                ));
            }
            limits.add(&directory)?;
            observed.insert(name.into(), directory);
        }
        let (definitions, catalog) =
            crate::service::capture_cohort_catalog(root, &identity, registry.snapshot())?;
        for (name, o) in catalog {
            limits.add(&o)?;
            observed.insert(name, o);
        }
        let libraries = observed
            .keys()
            .filter_map(|n: &String| {
                n.strip_prefix("catalog/")
                    .and_then(|s| s.split_once('/'))
                    .map(|(l, _)| l.to_string())
            })
            .collect::<BTreeSet<_>>();
        for lib in libraries {
            let o = Observed::directory(&root.join(&lib))?;
            limits.add(&o)?;
            observed.insert(format!("library/{lib}"), o);
        }
        for entry in fs::read_dir(root.join(".scheduler/logs"))? {
            let entry = entry?;
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| invalid("Invalid external batch filename"))?;
            let o = Observed::file(&entry.path(), limits.remaining() as u64)?;
            limits.add(&o)?;
            observed.insert(format!("external/{name}"), o);
            if observed.len() > 4096 {
                return Err(invalid("Complete capture entry capacity exceeded"));
            }
        }
        let mut next = input.clone();
        next.catalog = Some(serde_json::to_string(&definitions).map_err(invalid)?);
        let mut candidate = Candidate::convert(next)?;
        if before.catalog.is_some() && before.catalog != candidate.catalog {
            return Err(invalid(
                "Reviewed source catalog differs; no replacement adoption",
            ));
        }
        if before.catalog.is_some() {
            candidate.input_sha256.catalog = before.input_sha256.catalog.clone();
        }
        // Existing catalog writer now consumes this same pure prepublication
        // path/type plan. Capture validates it without staging or committing.
        for d in &definitions {
            let kind = match d.kind {
                catalog::Kind::Class => "*CLS",
                catalog::Kind::Jobd => "*JOBD",
                catalog::Kind::Routing => "*RTGE",
            };
            let _ = crate::service::CatalogPayloadPreparation::prepare(
                root,
                &root.join(&d.reference.spec),
                kind,
                "",
                "",
                d.payload.as_bytes(),
                "COHORT_CAPTURE",
            )?;
        }
        let mut entries = BTreeMap::new();
        let mut blobs = BTreeMap::new();
        for (name, o) in observed {
            if let Some(hash) = &o.metadata.sha256 {
                blobs.insert(hash.clone(), o.bytes);
            }
            entries.insert(name, o.metadata);
        }
        let archive = Archive {
            inventory: Inventory {
                root: root.into(),
                entries,
            },
            blobs,
        };
        archive.validate(&candidate)?;
        Ok(Self {
            candidate,
            archive,
            root: root.into(),
            input: input.clone(),
        })
    }
    pub fn candidate(&self) -> &Candidate {
        &self.candidate
    }
    pub fn inventory(&self) -> &Inventory {
        &self.archive.inventory
    }
    /// Reobserves source data with the same current identity and checks all
    /// bytes/metadata before preparation. Not a lock or a live-snapshot claim.
    pub fn revalidate(&self) -> io::Result<()> {
        let next = Self::collect(&self.root, &self.input)?;
        if next.archive != self.archive || next.candidate.catalog != self.candidate.catalog {
            return Err(invalid("Captured source changed before preparation"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
