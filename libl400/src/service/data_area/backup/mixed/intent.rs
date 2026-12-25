//! A separate two-resource decision. Never interpret or replay a retained
//! .catalog-pending entry. The service holds its original root lease and
//! either the exclusive catalog lock or the pre-admission startup boundary.
use super::*;
use crate::data::{Engine, transfer::RestoreTransaction};
use std::os::unix::ffi::OsStrExt;

#[cfg(test)]
mod tests;

const PENDING: &str = ".restore-library";
const RECORD: &str = ".transaction";

pub(in crate::service) fn pending(root: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(root.join(PENDING)) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Plan {
    library: String,
    old_inode: u64,
    new_inode: u64,
    old_hash: String,
    new_hash: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Decision {
    plan: Plan,
    transaction: RestoreTransaction,
    accounts: Accounts,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Accounts {
    filesystem: Identity,
    profiles: ProfileBindings,
    sql: Identity,
}

impl Accounts {
    pub(super) fn capture(entries: &[CatalogEntry], files: &FileSet) -> io::Result<Self> {
        let (filesystem, profiles) = observed_identity(entries, &[])?;
        Ok(Self {
            filesystem,
            profiles,
            sql: files::file_domain(files)?,
        })
    }

    fn check(&self) -> io::Result<()> {
        if !self.filesystem.same_accounts().map_err(bad)?
            || !self.sql.same_accounts().map_err(bad)?
        {
            return Err(bad("Library account identity changed"));
        }
        for (name, previous) in &self.profiles {
            if crate::identity::named_account(name)? != *previous {
                return Err(bad("Library profile binding changed"));
            }
        }
        Ok(())
    }
}

const MAX_RECORD: u64 = 4 * 1024 * 1024;

fn fingerprint(root: &Path) -> io::Result<String> {
    let mut hash = Sha256::new();
    let mut budget = (MAX_SIZE, MAX_FILES * 160);
    tree(root, &mut hash, &mut budget, 0)?;
    Ok(hash.finalize().iter().map(|x| format!("{x:02x}")).collect())
}

fn tree(path: &Path, hash: &mut Sha256, budget: &mut (u64, usize), depth: usize) -> io::Result<()> {
    if depth > 8 || budget.1 == 0 {
        return Err(bad("Library inventory too deep or too large"));
    }
    budget.1 -= 1;
    let before = fs::symlink_metadata(path)?;
    if !before.is_dir() && !(before.is_file() && before.nlink() == 1) {
        return Err(bad("Unsupported library entry"));
    }
    let mut f = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK)
        .open(path)?;
    if stamp(&before) != stamp(&f.metadata()?) {
        return Err(bad("Inventory entry changed"));
    }
    let metadata =
        serde_json::to_vec(&(before.uid(), before.gid(), before.mode(), attributes(&f)?))
            .map_err(bad)?;
    hash.update((metadata.len() as u64).to_be_bytes());
    hash.update(metadata);
    if before.is_dir() {
        let mut entries = BTreeSet::new();
        for item in fs::read_dir(path)? {
            if entries.len() == budget.1 {
                return Err(bad("Library exceeds inventory capacity"));
            }
            entries.insert(item?.file_name());
        }
        hash.update((entries.len() as u64).to_be_bytes());
        for name in entries {
            hash.update((name.as_bytes().len() as u64).to_be_bytes());
            hash.update(name.as_bytes());
            tree(&path.join(name), hash, budget, depth + 1)?;
        }
    } else {
        budget.0 = budget
            .0
            .checked_sub(before.len())
            .ok_or_else(|| bad("Library exceeds byte capacity"))?;
        hash.update(before.len().to_be_bytes());
        let mut remaining = before.len();
        let mut buffer = vec![0u8; 65536];
        while remaining > 0 {
            let n = remaining.min(buffer.len() as u64) as usize;
            f.read_exact(&mut buffer[..n])?;
            hash.update(&buffer[..n]);
            remaining -= n as u64;
        }
    }
    if stamp(&before) != stamp(&f.metadata()?)
        || stamp(&before) != stamp(&fs::symlink_metadata(path)?)
    {
        return Err(bad("Inventory changed while reading"));
    }
    Ok(())
}

fn move_exclusive(source: &Path, target: &Path) -> io::Result<()> {
    let from = CString::new(source.as_os_str().as_bytes())?;
    let to = CString::new(target.as_os_str().as_bytes())?;
    if unsafe {
        crate::util::renameat2(
            libc::AT_FDCWD,
            from.as_ptr(),
            libc::AT_FDCWD,
            to.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    } != 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

impl Plan {
    pub(super) fn inspect(root: &Path, stage: &Path, lib: &str) -> io::Result<Self> {
        check_name(lib)?;
        if matches!(lib, "QSYS" | "QUSRSYS" | "QTEMP") {
            return Err(bad("Reserved library"));
        }
        let old = root.join(lib);
        let new = stage.join(lib);
        let oldfd = private_dir(&old)?;
        let newfd = private_dir(&new)?;
        if fs::read_dir(&old)?.next().is_some()
            || fs::read_dir(&new)?.next().is_none()
            || oldfd.metadata()?.dev() != newfd.metadata()?.dev()
            || entry(&oldfd, lib.into(), true)? != entry(&newfd, lib.into(), true)?
        {
            return Err(bad("Restore needs the exact empty target library"));
        }
        newfd.sync_all()?;
        Ok(Self {
            library: lib.into(),
            old_inode: oldfd.metadata()?.ino(),
            new_inode: newfd.metadata()?.ino(),
            old_hash: fingerprint(&old)?,
            new_hash: fingerprint(&new)?,
        })
    }

    pub(super) fn prepare(
        &self,
        root: &Path,
        stage: &Path,
        tx: &RestoreTransaction,
        accounts: &Accounts,
    ) -> io::Result<()> {
        if &Self::inspect(root, stage, &self.library)? != self {
            return Err(bad("Staged generation changed before commit"));
        }
        let dir = private_dir(stage)?;
        let repository = private_dir(&root.join(".save-files"))?;
        let parent = private_dir(root)?;
        accounts.check()?;
        let data = serde_json::to_vec(
            &serde_json::json!({"plan":self,"transaction":tx,"accounts":accounts}),
        )
        .map_err(bad)?;
        if data.len() as u64 + 65 > MAX_RECORD {
            return Err(bad("Library recovery identity capacity exceeded"));
        }
        let mut record = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(stage.join(RECORD))?;
        record.set_permissions(fs::Permissions::from_mode(0o600))?;
        writeln!(record, "{}", digest(&data))?;
        record.write_all(&data)?;
        record.sync_all()?;
        dir.sync_all()?;
        move_exclusive(stage, &root.join(PENDING))?;
        parent.sync_all()?;
        repository.sync_all()
    }
}

fn read(stage: &Path) -> io::Result<Decision> {
    let path = stage.join(RECORD);
    let mut f = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK)
        .open(&path)?;
    let meta = f.metadata()?;
    if !meta.is_file()
        || meta.nlink() != 1
        || meta.uid() != unsafe { libc::geteuid() }
        || meta.mode() & 0o7777 != 0o600
        || !(66..=MAX_RECORD).contains(&meta.len())
    {
        return Err(bad("Invalid restore transaction"));
    }
    let mut bytes = vec![0; meta.len() as usize];
    f.read_exact(&mut bytes)?;
    let data = &bytes[65..];
    if bytes[64] != b'\n'
        || bytes[..64] != *digest(data).as_bytes()
        || stamp(&meta) != stamp(&fs::symlink_metadata(path)?)
    {
        return Err(bad("Restore transaction changed"));
    }
    let decision: Decision = serde_json::from_slice(data).map_err(bad)?;
    let lib = &decision.plan.library;
    check_name(lib)?;
    if matches!(lib.as_str(), "QSYS" | "QTEMP" | "QUSRSYS") || decision.transaction.xid < 3 {
        return Err(bad("Invalid restore identity"));
    }
    Ok(decision)
}

pub(super) fn finish(
    root: &Path,
    expected: Option<&Plan>,
    status: impl FnOnce(&RestoreTransaction) -> io::Result<bool>,
) -> io::Result<()> {
    let parent = private_dir(root)?;
    let stage = root.join(PENDING);
    let dir = private_dir(&stage)?;
    let decision = read(&stage)?;
    let plan = decision.plan;
    if expected.is_some_and(|e| e != &plan) {
        return Err(bad("Different library restore in progress"));
    }
    for item in fs::read_dir(&stage)? {
        let name = item?.file_name();
        if name != RECORD && name.as_bytes() != plan.library.as_bytes() {
            return Err(bad("Unknown restore transaction entry"));
        }
    }
    let committed = status(&decision.transaction)?;
    if committed {
        decision.accounts.check()?;
    }
    let source = stage.join(&plan.library);
    let destination = root.join(&plan.library);
    if source.try_exists()? {
        if Plan::inspect(root, &stage, &plan.library)? != plan {
            return Err(bad("Library recovery evidence differs"));
        }
        if committed {
            // POSIX rename can replace an empty directory only. All data and
            // xattrs were validated and flushed before the SQL decision.
            fs::rename(&source, &destination)?;
        }
    } else if !committed || fs::symlink_metadata(&source).is_ok() {
        return Err(bad("Staged library missing or linked"));
    }
    if committed
        && (private_dir(&destination)?.metadata()?.ino() != plan.new_inode
            || fingerprint(&destination)? != plan.new_hash)
    {
        return Err(bad("Published library generation differs"));
    }
    dir.sync_all()?;
    parent.sync_all()?;
    // Move the decision out of the admission path only after durability.
    // An interruption in cleanup can never erase the live library.
    let archive = root.join(".save-files");
    let repository = private_dir(&archive)?;
    let retired = crate::component_backup::private_stage()
        .prefix(".resolved-")
        .tempdir_in(archive)?;
    let retired_fd = private_dir(retired.path())?;
    move_exclusive(&stage, &retired.path().join("decision"))?;
    retired_fd.sync_all()?;
    repository.sync_all()?;
    parent.sync_all()?;
    retired.close()?;
    repository.sync_all()
}

pub(in crate::service) fn reconcile(root: &Path, database: Option<&dyn Engine>) -> io::Result<()> {
    if pending(root)? {
        let database =
            database.ok_or_else(|| bad("Library recovery requires the original database"))?;
        finish(root, None, |stamp| {
            database.library_restore_committed(stamp).map_err(bad)
        })?;
    }
    Ok(())
}
