//! Durable namespace and xattr changes. Only the daemon accesses this journal.
mod application_file;
pub(super) use application_file::remove_application_file;
pub(super) mod audit_view;
mod owned_attributes;
pub(super) use owned_attributes::PublicationRegistry;
#[cfg(test)]
pub(crate) use owned_attributes::with_attribute_observer;
pub(crate) use owned_attributes::{change_text_as_original, inspect_retained_attributes};
pub(crate) mod prepublication;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Component, Path, PathBuf};

const PENDING: &str = ".catalog-pending";
const AUDIT: &str = ".catalog-audit";
const STAGE: &str = ".catalog-stage";
pub(super) const RETAINED_CATALOG: &str = "Catalog intent or staging retained. Preserve for offline inspection. Restart cannot repair it (automatic replay and deletion disabled).";
// The production read-only audit viewer shares this bounded input limit;
// gating replay helpers must not remove its safety bound or its import.
const MAX_RECOVERY_BYTES: u64 = 1_048_576;
pub(crate) const ID_ATTR: &str = crate::object::L400_ID_ATTR;
fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct Identity {
    device: u64,
    inode: u64,
}
impl Identity {
    fn read(path: &Path) -> io::Result<Self> {
        let metadata = fs::symlink_metadata(path)?;
        if metadata.file_type().is_symlink() {
            return Err(invalid("Symbolic links are not catalog objects"));
        }
        Ok(Self {
            device: metadata.dev(),
            inode: metadata.ino(),
        })
    }
    fn check(&self, path: &Path) -> io::Result<()> {
        if &Self::read(path)? != self {
            return Err(invalid("Object identity changed during catalog recovery"));
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "action", deny_unknown_fields)]
enum Action {
    SpoolQueueRename {
        path: PathBuf,
        identity: Identity,
        spool_identity: Identity,
        previous: crate::spool::QueueRef,
        next: crate::spool::QueueRef,
        before_hash: String,
        after_hash: String,
    },
    Attributes {
        path: PathBuf,
        identity: Identity,
        values: BTreeMap<String, Option<Vec<u8>>>,
        before: BTreeMap<String, Option<Vec<u8>>>,
    },
    Move {
        from: PathBuf,
        to: PathBuf,
        identity: Identity,
    },
    RemoveEmptyLibrary {
        path: PathBuf,
        identity: Identity,
        object_id: String,
    },
    RemoveApplicationFile {
        file: application_file::Removal,
    },
    Remove {
        path: PathBuf,
        identity: Identity,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Operation {
    version: u32,
    id: String,
    actor_uid: u32,
    profile: String,
    job: String,
    command: String,
    recorded_at: u64,
    next: usize,
    actions: Vec<Action>,
}
fn sync_directory(path: &Path) -> io::Result<()> {
    File::open(path)?.sync_all()
}
fn random_id() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}
fn relative(root: &Path, path: &Path) -> io::Result<PathBuf> {
    path.strip_prefix(root)
        .map(Path::to_path_buf)
        .map_err(|_| invalid("Object outside service root"))
}
fn resolve(root: &Path, path: &Path) -> io::Result<PathBuf> {
    if path.as_os_str().is_empty()
        || path
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(invalid("Invalid catalog journal path"));
    }
    let mut result = root.to_path_buf();
    for component in path.components() {
        result.push(component);
        match fs::symlink_metadata(&result) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Err(invalid("Symbolic link in catalog journal path"));
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(result)
}
#[cfg(test)]
fn apply(root: &Path, action: &Action) -> io::Result<()> {
    apply_using(root, action, None)
}
fn apply_using(
    root: &Path,
    action: &Action,
    live_spool: Option<&mut crate::spool::Store>,
) -> io::Result<()> {
    match action {
        Action::SpoolQueueRename {
            path,
            identity,
            spool_identity,
            previous,
            next,
            before_hash,
            after_hash,
        } => {
            let object = resolve(root, path)?;
            identity.check(&object)?;
            if object_id(&object)? != previous.object_id
                || crate::object::describe_object(&object)
                    .map_err(invalid)?
                    .objtype
                    != "*OUTQ"
                || object != root.join(&next.library).join(&next.name)
            {
                return Err(invalid("Catalog/spool rename object mismatch"));
            }
            let directory = resolve(root, Path::new(".spool"))?;
            spool_identity.check(&directory)?;
            match live_spool {
                Some(store) => {
                    if store.directory()? != directory {
                        return Err(invalid("Spool root mismatch"));
                    }
                    store.recover_queue_rename(previous, next, before_hash, after_hash)
                }
                None => crate::spool::Store::open_for_catalog_recovery(&directory)?
                    .recover_queue_rename(previous, next, before_hash, after_hash),
            }
        }
        Action::Attributes {
            path,
            identity,
            values,
            ..
        } => {
            let path = resolve(root, path)?;
            identity.check(&path)?;
            for (name, value) in values {
                if !name.starts_with("user.l400.") {
                    return Err(invalid("Invalid catalog attribute"));
                }
                match value {
                    Some(value) => xattr::set(&path, name, value)?,
                    None => {
                        if xattr::get(&path, name)?.is_some() {
                            xattr::remove(&path, name)?;
                        }
                    }
                }
            }
            File::open(path)?.sync_all()
        }
        Action::Move { from, to, identity } => {
            let from = resolve(root, from)?;
            let to = resolve(root, to)?;
            if from.exists() {
                identity.check(&from)?;
                if to.exists() {
                    return Err(invalid("Catalog destination already exists"));
                }
                fs::rename(&from, &to)?;
            } else {
                identity.check(&to)?;
            }
            sync_directory(
                to.parent()
                    .ok_or_else(|| invalid("Missing destination parent"))?,
            )?;
            sync_directory(
                from.parent()
                    .ok_or_else(|| invalid("Missing source parent"))?,
            )
        }
        Action::RemoveApplicationFile { file } => file.apply(root),
        Action::RemoveEmptyLibrary {
            path,
            identity,
            object_id: expected,
        } => {
            let name = path.to_str().ok_or_else(|| invalid("Invalid library"))?;
            validate_removable_library(name)?;
            let path = resolve(root, path)?;
            match fs::symlink_metadata(&path) {
                Ok(metadata) => {
                    identity.check(&path)?;
                    if !metadata.is_dir()
                        || metadata.dev() != fs::metadata(root)?.dev()
                        || object_id(&path)? != *expected
                        || xattr::get(&path, "user.l400.objtype")?.as_deref() != Some(b"*LIB")
                        || xattr::get(&path, crate::auth::L400_AUTH_LIST_ATTR)?.is_some()
                    {
                        return Err(invalid("Library identity or binding changed"));
                    }
                    // Never use recursive deletion here, including during recovery.
                    fs::remove_dir(&path)?;
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
            sync_directory(root)
        }
        Action::Remove { path, identity } => {
            let path = resolve(root, path)?;
            if path.exists() {
                identity.check(&path)?;
                if path.is_dir() {
                    fs::remove_dir_all(&path)?;
                } else {
                    fs::remove_file(&path)?;
                }
            }
            sync_directory(
                path.parent()
                    .ok_or_else(|| invalid("Missing deletion parent"))?,
            )
        }
    }
}
#[cfg(test)]
fn resume(root: &Path, operation: &mut Operation) -> io::Result<()> {
    resume_using(root, operation, None)
}
fn resume_using(
    root: &Path,
    operation: &mut Operation,
    mut live_spool: Option<&mut crate::spool::Store>,
) -> io::Result<()> {
    if operation.version != 1
        || operation.next > operation.actions.len()
        || operation.id.len() != 32
        || !operation.id.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(invalid("Unsupported or damaged catalog operation"));
    }
    let pending = root.join(PENDING).join(format!("{}.json", operation.id));
    while operation.next < operation.actions.len() {
        apply_using(
            root,
            &operation.actions[operation.next],
            live_spool.as_deref_mut(),
        )?;
        operation.next += 1;
        crate::persistence::atomic_write(&pending, &serde_json::to_vec(operation)?, 0o600)?;
    }
    let audit = root.join(AUDIT).join(format!("{}.json", operation.id));
    if audit.exists() {
        return Err(invalid("Duplicate catalog audit identity"));
    }
    fs::rename(&pending, &audit)?;
    sync_directory(&root.join(AUDIT))?;
    sync_directory(&root.join(PENDING))
}
fn commit(root: &Path, command: &str, actions: Vec<Action>) -> io::Result<()> {
    commit_using(root, command, actions, None)
}
fn commit_using(
    root: &Path,
    command: &str,
    actions: Vec<Action>,
    live_spool: Option<&mut crate::spool::Store>,
) -> io::Result<()> {
    if pending(root)? {
        return Err(invalid(RETAINED_CATALOG));
    }
    let context = crate::context::current()
        .ok_or_else(|| invalid("Catalog change requires authenticated session"))?;
    let mut operation = Operation {
        version: 1,
        id: random_id()?,
        actor_uid: context.identity.uid,
        profile: context.identity.profile,
        job: context
            .qtemp
            .parent()
            .and_then(Path::file_name)
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default(),
        command: command.into(),
        recorded_at: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(invalid)?
            .as_secs(),
        next: 0,
        actions,
    };
    let payload = serde_json::to_vec(&operation)?;
    if payload.len() > 1_000_000 {
        return Err(invalid("Catalog change exceeds journal limit"));
    }
    crate::persistence::atomic_write(
        &root.join(PENDING).join(format!("{}.json", operation.id)),
        &payload,
        0o600,
    )?;
    // Capture the actual staged inodes before the first rename. Evidence can
    // only be issued by the live owner after the audit commit succeeds.
    let publications: Vec<_> = operation
        .actions
        .iter()
        .filter_map(|action| {
            let (from, to, id) = match action {
                Action::Move { from, to, identity } => (from, to, identity),
                Action::Attributes { path, identity, .. } => (path, path, identity),
                _ => return None,
            };
            let staged = from.starts_with(STAGE) && from.components().count() == 3;
            super::signoff::prepare(
                &operation.job,
                &operation.command,
                from,
                to,
                (id.device, id.inode),
                staged,
            )
        })
        .collect();
    resume_using(root, &mut operation, live_spool)?;
    for publication in publications {
        publication.complete();
    }
    Ok(())
}
pub(crate) fn pending(root: &Path) -> io::Result<bool> {
    Ok(fs::read_dir(root.join(PENDING))?.next().is_some()
        || super::data_area::backup::mixed::pending(root)?)
}
#[cfg(test)]
fn read_operation(path: &Path) -> io::Result<Operation> {
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file()
        || metadata.nlink() != 1
        || metadata.uid() != unsafe { libc::geteuid() }
        || metadata.mode() & 0o077 != 0
        || metadata.len() > MAX_RECOVERY_BYTES
    {
        return Err(invalid("Unsafe or oversized catalog recovery record"));
    }
    let bytes = crate::persistence::read_bounded(file, MAX_RECOVERY_BYTES)?;
    serde_json::from_slice(&bytes).map_err(invalid)
}
/// Fresh startup may initialize private directories but cannot dispose of or
/// replay an existing intent, including a temporary or malformed record. This
/// is an emptiness observation, not an atomic lifetime or recovery authority.
pub(crate) fn initialize_retaining(root: &Path) -> io::Result<()> {
    // Inspect existing directories first, so refusal does not manufacture
    // additional catalogue directories beside the retained evidence. The
    // Service caller holds the original root lock; this is not an atomic
    // defence against namespace changes by non-cooperating external actors.
    for directory in [PENDING, AUDIT, STAGE] {
        let path = root.join(directory);
        match fs::symlink_metadata(&path) {
            Ok(_) => super::private_directory(&path)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    for directory in [PENDING, STAGE] {
        let mut entries = match fs::read_dir(root.join(directory)) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        if entries.next().transpose()?.is_some() {
            return Err(invalid(RETAINED_CATALOG));
        }
    }
    for directory in [PENDING, AUDIT, STAGE] {
        super::private_directory(&root.join(directory))?;
    }
    Ok(())
}

// Historical replay is a legacy fixture helper, not a production startup API.
// Its tests do not qualify the new RetainOnly admission boundary.
#[cfg(test)]
pub(crate) fn recover(root: &Path) -> io::Result<()> {
    for directory in [PENDING, AUDIT, STAGE] {
        super::private_directory(&root.join(directory))?;
    }
    for entry in fs::read_dir(root.join(PENDING))? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(".l400-") && name.ends_with(".tmp") {
            fs::remove_file(entry.path())?;
            continue;
        }
        if !entry.file_type()?.is_file() {
            return Err(invalid("Unexpected catalog recovery entry"));
        }
        let mut operation = read_operation(&entry.path())?;
        if name != format!("{}.json", operation.id) {
            return Err(invalid("Catalog journal identity mismatch"));
        }
        resume(root, &mut operation)?;
    }
    // A staged object without a published intent was never committed.
    for entry in fs::read_dir(root.join(STAGE))? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.len() != 32
            || !name.bytes().all(|b| b.is_ascii_hexdigit())
            || !entry.file_type()?.is_dir()
        {
            return Err(invalid("Unexpected catalog staging entry"));
        }
        fs::remove_dir_all(entry.path())?;
    }
    sync_directory(&root.join(STAGE))
}
pub(crate) fn object_id(path: &Path) -> io::Result<String> {
    if let Some(bytes) = xattr::get(path, ID_ATTR)? {
        return String::from_utf8(bytes).map_err(|_| invalid("Invalid object ID"));
    }
    let identity = Identity::read(path)?;
    Ok(format!("FS:{}:{}", identity.device, identity.inode))
}
pub(crate) fn attributes(
    root: &Path,
    path: &Path,
    command: &str,
    values: BTreeMap<String, Option<Vec<u8>>>,
) -> io::Result<()> {
    commit(root, command, vec![attribute_action(root, path, values)?])
}
type AttributeChange = (PathBuf, BTreeMap<String, Option<Vec<u8>>>);
pub(super) fn list_attributes(
    root: &Path,
    command: &str,
    changes: Vec<AttributeChange>,
) -> io::Result<()> {
    let actions = changes
        .into_iter()
        .map(|(path, values)| attribute_action(root, &path, values))
        .collect::<io::Result<_>>()?;
    commit(root, command, actions)
}
pub(super) fn delete_list(root: &Path, path: &Path) -> io::Result<()> {
    commit(root, "DLTAUTL", movement_actions(root, path, None)?)
}
fn attribute_action(
    root: &Path,
    path: &Path,
    mut values: BTreeMap<String, Option<Vec<u8>>>,
) -> io::Result<Action> {
    let identity = Identity::read(path)?;
    if xattr::get(path, ID_ATTR)?.is_none() {
        values.insert(ID_ATTR.into(), Some(object_id(path)?.into_bytes()));
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(invalid)?
        .as_secs()
        .to_string();
    values.insert(
        crate::object::L400_CHANGED_ATTR.into(),
        Some(now.into_bytes()),
    );
    Ok(Action::Attributes {
        path: relative(root, path)?,
        identity,
        before: values
            .keys()
            .map(|key| Ok((key.clone(), xattr::get(path, key)?)))
            .collect::<io::Result<_>>()?,
        values,
    })
}
pub(super) fn validate_removable_library(name: &str) -> io::Result<()> {
    crate::object::validate_object_name(name).map_err(invalid)?;
    if name != name.to_ascii_uppercase() || matches!(name, "QSYS" | "QGPL" | "QUSRSYS" | "QTEMP") {
        return Err(invalid("Reserved or noncanonical library"));
    }
    Ok(())
}

pub(super) fn remove_empty_library(root: &Path, name: &str, expected: &str) -> io::Result<()> {
    validate_removable_library(name)?;
    let path = root.join(name);
    let identity = Identity::read(&path)?;
    if identity.device != fs::metadata(root)?.dev()
        || object_id(&path)? != expected
        || xattr::get(&path, "user.l400.objtype")?.as_deref() != Some(b"*LIB")
        || xattr::get(&path, crate::auth::L400_AUTH_LIST_ATTR)?.is_some()
    {
        return Err(invalid("Library identity or binding changed"));
    }
    if fs::read_dir(&path)?.next().transpose()?.is_some() {
        return Err(invalid("Library is not empty"));
    }
    commit(
        root,
        "DLTLIB",
        vec![Action::RemoveEmptyLibrary {
            path: name.into(),
            identity,
            object_id: expected.into(),
        }],
    )
}

pub(crate) fn create_library(root: &Path, name: &str, text: &str) -> io::Result<()> {
    let target = root.join(name);
    if target.exists() {
        return Err(invalid("Library already exists"));
    }
    let stage = root.join(STAGE).join(random_id()?);
    fs::create_dir(&stage)?;
    let object = stage.join(name);
    fs::create_dir(&object)?;
    crate::object::catalog_object(&object, "*LIB", Some("LIB"), Some(text)).map_err(invalid)?;
    xattr::set(&object, ID_ATTR, random_id()?.as_bytes())?;
    File::open(&object)?.sync_all()?;
    sync_directory(&stage)?;
    sync_directory(&root.join(STAGE))?;
    let identity = Identity::read(&object)?;
    commit(
        root,
        "CRTLIB",
        vec![Action::Move {
            from: relative(root, &object)?,
            to: relative(root, &target)?,
            identity,
        }],
    )?;
    fs::remove_dir(stage)?;
    sync_directory(&root.join(STAGE))
}
pub(crate) fn move_or_delete(
    root: &Path,
    path: &Path,
    destination: Option<&Path>,
) -> io::Result<()> {
    if xattr::get(path, crate::auth::L400_AUTH_LIST_ATTR)?.is_some() {
        return Err(invalid(
            "Detach the authorization list before renaming or deleting this object",
        ));
    }
    let actions = movement_actions(root, path, destination)?;
    commit(
        root,
        if destination.is_some() {
            "RNMOBJ"
        } else {
            "DLTOBJ"
        },
        actions,
    )
}
fn movement_actions(
    root: &Path,
    path: &Path,
    destination: Option<&Path>,
) -> io::Result<Vec<Action>> {
    let identity = Identity::read(path)?;
    let parent = path
        .parent()
        .ok_or_else(|| invalid("Missing object parent"))?;
    if identity.device != fs::metadata(parent)?.dev() {
        return Err(invalid(
            "Mounted objects require storage-specific administration",
        ));
    }
    crate::storage::close_sled_under(path).map_err(invalid)?;
    let mut actions = Vec::new();
    // Preserve identity across rename even for objects predating the ID xattr.
    if xattr::get(path, ID_ATTR)?.is_none() {
        actions.push(Action::Attributes {
            path: relative(root, path)?,
            identity: identity.clone(),
            values: [(ID_ATTR.into(), Some(object_id(path)?.into_bytes()))].into(),
            before: [(ID_ATTR.into(), None)].into(),
        });
    }
    let target = match destination {
        Some(path) => path.to_path_buf(),
        None => parent.join(format!(".l400-trash-{}", random_id()?)),
    };
    match fs::symlink_metadata(&target) {
        Ok(_) => return Err(invalid("Object destination already exists")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    actions.push(Action::Move {
        from: relative(root, path)?,
        to: relative(root, &target)?,
        identity: identity.clone(),
    });
    if destination.is_some() {
        let name = crate::object::L400_CHANGED_ATTR;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(invalid)?
            .as_secs()
            .to_string();
        actions.push(Action::Attributes {
            path: relative(root, &target)?,
            identity: identity.clone(),
            values: [(name.into(), Some(now.into_bytes()))].into(),
            before: [(name.into(), xattr::get(path, name)?)].into(),
        });
    }
    if destination.is_none() {
        actions.push(Action::Remove {
            path: relative(root, &target)?,
            identity,
        });
    }
    Ok(actions)
}
pub(crate) fn rename_registered_output_queue(
    root: &Path,
    path: &Path,
    target: &Path,
    store: &mut crate::spool::Store,
    previous: &crate::spool::QueueRef,
    next: &crate::spool::QueueRef,
) -> io::Result<()> {
    if store.directory()? != root.join(".spool")
        || object_id(path)? != previous.object_id
        || path != root.join(&previous.library).join(&previous.name)
        || target != root.join(&next.library).join(&next.name)
    {
        return Err(invalid("Registered OUTQ catalog binding mismatch"));
    }
    let (before_hash, after_hash) = store.prepare_queue_rename(previous, next)?;
    let mut actions = movement_actions(root, path, Some(target))?;
    actions.push(Action::SpoolQueueRename {
        path: relative(root, target)?,
        identity: Identity::read(path)?,
        spool_identity: Identity::read(&root.join(".spool"))?,
        previous: previous.clone(),
        next: next.clone(),
        before_hash,
        after_hash,
    });
    commit_using(root, "RNMOBJ", actions, Some(store))
}

fn copied_program_mode(source_mode: u32) -> u32 {
    source_mode & 0o777
}

pub(crate) fn copy_program(root: &Path, source: &Path, destination: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let object = crate::object::describe_object(source).map_err(invalid)?;
    let metadata = fs::symlink_metadata(source)?;
    if !metadata.is_file()
        || !matches!(
            object.objtype.as_str(),
            "*PGM" | "*MODULE" | "*SRVPGM" | "*CMD"
        )
    {
        return Err(invalid("Copy requires a regular program or command object"));
    }
    if destination.exists() {
        return Err(invalid("Copy destination already exists"));
    }
    let manifest = xattr::get(source, crate::storage::L400_TOOLCHAIN_MANIFEST_ATTR)?;
    if manifest.is_some() {
        crate::storage::verify_toolchain_manifest(source).map_err(invalid)?;
    }
    let stage = root.join(STAGE).join(random_id()?);
    fs::create_dir(&stage)?;
    let target = stage.join(
        destination
            .file_name()
            .ok_or_else(|| invalid("Missing destination name"))?,
    );
    let result = (|| {
        fs::copy(source, &target)?;
        fs::set_permissions(
            &target,
            fs::Permissions::from_mode(copied_program_mode(metadata.permissions().mode())),
        )?;
        crate::object::catalog_object(
            &target,
            &object.objtype,
            object.attribute.as_deref(),
            object.text.as_deref(),
        )
        .map_err(invalid)?;
        // A copy is a new authority boundary; source private grants are not inherited.
        crate::auth::set_object_authorities(
            &target,
            &[("*PUBLIC".into(), crate::auth::L400Authority::Exclude)].into(),
        )
        .map_err(invalid)?;
        for key in [
            crate::storage::L400_TOOLCHAIN_MANIFEST_ATTR,
            "user.l400.toolchain",
            "user.l400.toolchain_version",
        ] {
            if let Some(value) = xattr::get(source, key)? {
                xattr::set(&target, key, &value)?;
            }
        }
        if manifest.is_some() {
            crate::storage::verify_toolchain_manifest(&target).map_err(invalid)?;
        }
        File::open(&target)?.sync_all()?;
        sync_directory(&stage)?;
        sync_directory(&root.join(STAGE))?;
        commit(
            root,
            "CPYOBJ",
            vec![Action::Move {
                from: relative(root, &target)?,
                to: relative(root, destination)?,
                identity: Identity::read(&target)?,
            }],
        )
    })();
    if !pending(root)? && stage.exists() {
        fs::remove_dir_all(&stage)?;
        sync_directory(&root.join(STAGE))?;
    }
    result
}

pub(super) struct ProgramMetadata<'a> {
    pub object_type: &'a str,
    pub attribute: &'a str,
    pub text: &'a str,
    pub compiler: &'a str,
    pub source: &'a str,
    pub command: &'a str,
    pub inputs: Option<&'a str>,
}

/// Import bytes, never worker xattrs. A replacement preserves the existing
/// ownership and grants; its old generation survives until publication commits.
pub(super) fn publish_program(
    root: &Path,
    destination: &Path,
    bytes: &[u8],
    replacing: bool,
    metadata: &ProgramMetadata<'_>,
) -> io::Result<()> {
    use std::{io::Write, os::unix::fs::PermissionsExt};
    if !matches!(metadata.object_type, "*PGM" | "*MODULE") {
        return Err(invalid("Unsupported compiled catalog object type"));
    }
    if replacing
        && destination.try_exists()?
        && xattr::get(destination, crate::auth::L400_AUTH_LIST_ATTR)?.is_some()
    {
        return Err(invalid(
            "Detach the authorization list before replacing this program",
        ));
    }
    let stage = root.join(STAGE).join(random_id()?);
    fs::create_dir(&stage)?;
    let target = stage.join("new");
    let result = (|| {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&target)?;
        file.write_all(bytes)?;
        crate::object::catalog_object(
            &target,
            metadata.object_type,
            Some(metadata.attribute),
            Some(metadata.text),
        )
        .map_err(invalid)?;
        crate::auth::set_object_authorities(
            &target,
            &[("*PUBLIC".into(), crate::auth::L400Authority::Exclude)].into(),
        )
        .map_err(invalid)?;
        if replacing {
            for key in [
                crate::object::L400_OWNER_ATTR,
                crate::object::L400_OWNER_UID_ATTR,
                crate::auth::L400_AUTH_ATTR,
                crate::auth::L400_AUTH_VERSION_ATTR,
                crate::auth::L400_AUTH_MANIFEST_ATTR,
                crate::auth::L400_GROUP_AUTH_ATTR,
                ID_ATTR,
            ] {
                match xattr::get(destination, key)? {
                    Some(value) => xattr::set(&target, key, &value)?,
                    None if xattr::get(&target, key)?.is_some() => xattr::remove(&target, key)?,
                    None => {}
                }
            }
        }
        crate::storage::write_toolchain_manifest(
            &target,
            metadata.compiler,
            env!("CARGO_PKG_VERSION"),
            Some(metadata.source),
        )
        .map_err(invalid)?;
        if let Some(inputs) = metadata.inputs {
            let key = crate::storage::L400_TOOLCHAIN_MANIFEST_ATTR;
            let mut manifest =
                xattr::get(&target, key)?.ok_or_else(|| invalid("Missing toolchain manifest"))?;
            manifest.extend_from_slice(inputs.as_bytes());
            xattr::set(&target, key, &manifest)?;
        }
        file.set_permissions(fs::Permissions::from_mode(
            if metadata.object_type == "*MODULE" {
                0o600
            } else {
                0o700
            },
        ))?;
        file.sync_all()?;
        sync_directory(&stage)?;
        sync_directory(&root.join(STAGE))?;
        let mut actions = Vec::new();
        if replacing {
            actions.push(Action::Move {
                from: relative(root, destination)?,
                to: relative(root, &stage.join("old"))?,
                identity: Identity::read(destination)?,
            });
        }
        actions.push(Action::Move {
            from: relative(root, &target)?,
            to: relative(root, destination)?,
            identity: Identity::read(&target)?,
        });
        if replacing {
            actions.push(Action::Remove {
                path: relative(root, &stage.join("old"))?,
                identity: Identity::read(destination)?,
            });
        }
        commit(root, metadata.command, actions)
    })();
    if !pending(root)? {
        fs::remove_dir_all(stage)?;
        sync_directory(&root.join(STAGE))?;
    }
    result
}

/// Publish an SRC directory through the same recoverable namespace journal.
pub(crate) fn create_source_file(root: &Path, destination: &Path, text: &str) -> io::Result<()> {
    if fs::symlink_metadata(destination).is_ok() {
        return Err(invalid("Source file already exists"));
    }
    let stage = root.join(STAGE).join(random_id()?);
    fs::create_dir(&stage)?;
    let target = stage.join("source");
    fs::create_dir(&target)?;
    crate::object::catalog_object(&target, "*FILE", Some("SRC"), Some(text)).map_err(invalid)?;
    crate::auth::set_object_authorities(
        &target,
        &[("*PUBLIC".into(), crate::auth::L400Authority::Exclude)].into(),
    )
    .map_err(invalid)?;
    File::open(&target)?.sync_all()?;
    sync_directory(&stage)?;
    sync_directory(&root.join(STAGE))?;
    commit(
        root,
        "CRTSRCPF",
        vec![Action::Move {
            from: relative(root, &target)?,
            to: relative(root, destination)?,
            identity: Identity::read(&target)?,
        }],
    )?;
    fs::remove_dir(stage)?;
    sync_directory(&root.join(STAGE))
}

fn validate_restored_message_object(path: &Path) -> io::Result<()> {
    validate_restored_catalog_object(path, false)
}
fn validate_restored_catalog_object(path: &Path, spool_queue: bool) -> io::Result<()> {
    use xattr::FileExt;
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)?;
    let bytes = |key: &str| {
        file.get_xattr(key)?
            .ok_or_else(|| invalid(format!("Restored message metadata missing: {key}")))
    };
    if !spool_queue && bytes("user.l400.objtype")? == b"*MSGF" {
        return super::message_file::catalog::snapshot(path)
            .map(|_| ())
            .map_err(invalid);
    }
    let text = |key: &str| String::from_utf8(bytes(key)?).map_err(invalid);
    let number = |key: &str| text(key)?.parse::<u64>().map_err(invalid);
    let id = text(crate::object::L400_ID_ATTR)?;
    let valid_id = id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
        || id.strip_prefix("FS:").is_some_and(|s| {
            s.split_once(':')
                .is_some_and(|(dev, ino)| dev.parse::<u64>().is_ok() && ino.parse::<u64>().is_ok())
        });
    let description = text(crate::object::L400_TEXT_ATTR)?;
    let created = number(crate::object::L400_CREATED_ATTR)?;
    let kind = bytes("user.l400.objtype")?;
    let library = kind == b"*LIB";
    let size = number(crate::object::L400_SIZE_ATTR)?;
    if (spool_queue && !library && kind != b"*OUTQ")
        || (!spool_queue && !library && kind != b"*MSGQ")
        || bytes(crate::object::L400_OBJATTR_ATTR)?
            != if library {
                b"LIB".as_slice()
            } else if spool_queue {
                b"OUTQ".as_slice()
            } else {
                b"MSGQ".as_slice()
            }
        || !valid_id
        || (spool_queue
            && (id.len() != 32
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())))
        || text(crate::object::L400_OWNER_ATTR)?.is_empty()
        || number(crate::object::L400_OWNER_UID_ATTR)? > u64::from(u32::MAX)
        || (!library && size != 0)
        || number(crate::storage::L400_DATA_FORMAT_VERSION_ATTR)?
            != u64::from(crate::storage::L400_DATA_FORMAT_VERSION)
        || created == 0
        || number(crate::object::L400_CHANGED_ATTR)? < created
        || description.len() > 256
        || description.contains('\0')
    {
        return Err(invalid("Invalid restored message catalog metadata"));
    }
    let grants = crate::auth::get_object_authorities(path).map_err(invalid)?;
    for (key, value) in crate::auth::authority_attributes(path, &grants).map_err(invalid)? {
        if file.get_xattr(&key)?.as_ref() != Some(&value) {
            return Err(invalid(
                "Restored message catalog authority manifest or UID projection differs",
            ));
        }
    }
    Ok(())
}

/// Publish missing referenced private libraries and carriers before messages.
/// The root lease and caller's package/catalog revalidation cover one intent.
pub(crate) fn restore_messages(
    root: &Path,
    messages: &Path,
    files: &[&crate::component_backup::CatalogEntry],
    validate: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    restore_component(root, messages, files, false, |_| validate())
}
pub(crate) fn restore_spool(
    root: &Path,
    spool: &Path,
    files: &[&crate::component_backup::CatalogEntry],
    validate: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<()> {
    restore_component(root, spool, files, true, validate)
}
fn restore_component(
    root: &Path,
    messages: &Path,
    files: &[&crate::component_backup::CatalogEntry],
    spool: bool,
    validate: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    use xattr::FileExt;
    let context =
        crate::context::current().ok_or_else(|| invalid("Offline restore identity required"))?;
    for entry in files {
        let parts = Path::new(&entry.path).components().collect::<Vec<_>>();
        let kind = entry.attributes.get("user.l400.objtype").map(Vec::as_slice);
        if entry.directory != (kind == Some(b"*LIB"))
            || parts.len() != if entry.directory { 1 } else { 2 }
            || entry.uid != context.identity.uid
            || entry.gid != unsafe { libc::getegid() }
            || entry.mode != if entry.directory { 0o700 } else { 0o600 }
            || if spool {
                !matches!(kind, Some(b"*LIB" | b"*OUTQ"))
            } else {
                !matches!(kind, Some(b"*LIB" | b"*MSGQ" | b"*MSGF"))
            }
            || if entry.directory {
                entry.path == "QSYS" || entry.content.is_some()
            } else {
                entry.content.as_deref()
                    != Some("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
            }
            || entry
                .attributes
                .keys()
                .any(|k| !k.starts_with("user.l400."))
        {
            return Err(invalid(
                "Message catalog recovery requires current UID/GID, private0700 libraries/private0600 empty carriers and user.l400 metadata; QSYS must be independently restored",
            ));
        }
        for part in parts {
            let Component::Normal(name) = part else {
                return Err(invalid("Invalid message recovery path"));
            };
            crate::object::validate_object_name(
                name.to_str()
                    .ok_or_else(|| invalid("NonUTF8 catalog name"))?,
            )
            .map_err(invalid)?;
        }
        let target = resolve(root, Path::new(&entry.path))?;
        match fs::symlink_metadata(target) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Ok(_) => {
                return Err(invalid(
                    "Message catalog recovery never overwrites existing objects",
                ));
            }
            Err(e) => return Err(e),
        }
    }
    let prefix = if spool {
        ".spool-restore-"
    } else {
        ".messages-restore-"
    };
    if messages.parent() != Some(root)
        || !messages
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with(prefix))
    {
        return Err(invalid("Unexpected staged messages location"));
    }
    if spool {
        // Initialize missing journal directories only. Never replay/repair an
        // existing intent, alter existing modes or discard orphan staging.
        super::require_component_catalog_ready(root)?;
        let mut missing = Vec::new();
        for name in [PENDING, AUDIT, STAGE] {
            match fs::symlink_metadata(root.join(name)) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => missing.push(name),
                Err(e) => return Err(e),
                Ok(m)
                    if m.is_dir()
                        && !m.file_type().is_symlink()
                        && m.uid() == context.identity.uid
                        && m.gid() == unsafe { libc::getegid() }
                        && m.mode() & 0o7777 == 0o700 => {}
                _ => {
                    return Err(invalid(
                        "Unsafe existing catalog journal directory; no repair",
                    ));
                }
            }
        }
        for name in missing {
            fs::DirBuilder::new().mode(0o700).create(root.join(name))?;
        }
        sync_directory(root)?;
        super::require_component_catalog_ready(root)?;
    }
    for name in [PENDING, AUDIT, STAGE] {
        let metadata = fs::symlink_metadata(resolve(root, Path::new(name))?)?;
        if !metadata.is_dir()
            || metadata.uid() != context.identity.uid
            || metadata.gid() != unsafe { libc::getegid() }
            || metadata.mode() & 0o7777 != 0o700
        {
            return Err(invalid(
                "Existing private catalog journal directories required; no repair",
            ));
        }
    }
    let parent = resolve(root, Path::new(STAGE))?;
    let stage = parent.join(random_id()?);
    fs::DirBuilder::new().mode(0o700).create(&stage)?;
    let result = (|| {
        let mut actions = Vec::new();
        let mut pinned = Vec::new();
        let mut libraries = BTreeMap::new();
        for (index, entry) in files.iter().filter(|entry| entry.directory).enumerate() {
            let path = stage.join(format!("L{index:04}"));
            fs::DirBuilder::new().mode(0o700).create(&path)?;
            let directory = fs::OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
                .open(&path)?;
            for (key, value) in &entry.attributes {
                directory.set_xattr(key, value)?;
            }
            let identity = Identity::read(&path)?;
            actions.push(Action::Move {
                from: relative(root, &path)?,
                to: PathBuf::from(&entry.path),
                identity: identity.clone(),
            });
            libraries.insert(entry.path.as_str(), path.clone());
            pinned.push((directory, path, identity, *entry));
        }
        for (index, entry) in files.iter().filter(|entry| !entry.directory).enumerate() {
            let (library, name) = entry
                .path
                .split_once('/')
                .ok_or_else(|| invalid("Missing library"))?;
            let path = libraries.get(library).map_or_else(
                || stage.join(format!("M{index:04}")),
                |parent| parent.join(name),
            );
            let file = fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .mode(0o600)
                .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
                .open(&path)?;
            for (key, value) in &entry.attributes {
                file.set_xattr(key, value)?;
            }
            file.sync_all()?;
            let identity = Identity::read(&path)?;
            if !libraries.contains_key(library) {
                actions.push(Action::Move {
                    from: relative(root, &path)?,
                    to: PathBuf::from(&entry.path),
                    identity: identity.clone(),
                });
            }
            pinned.push((file, path, identity, *entry));
        }
        // Moving this directory preserves the wait registry's prepared inode binding.
        let component_name = if spool { "spool" } else { "messages" };
        let component = stage.join(component_name);
        fs::rename(messages, &component)?;
        actions.push(Action::Move {
            from: relative(root, &component)?,
            to: PathBuf::from(if spool { ".spool" } else { ".messages" }),
            identity: Identity::read(&component)?,
        });
        sync_directory(&component)?;
        sync_directory(&stage)?;
        sync_directory(&parent)?;
        sync_directory(root)?;
        validate(&component)?;
        for (name, path) in &libraries {
            let expected = files
                .iter()
                .filter(|entry| !entry.directory)
                .filter_map(|entry| entry.path.split_once('/'))
                .filter(|(library, _)| library == name)
                .map(|(_, name)| name.to_owned())
                .collect::<std::collections::BTreeSet<_>>();
            let actual = fs::read_dir(path)?
                .map(|entry| {
                    entry?
                        .file_name()
                        .into_string()
                        .map_err(|_| invalid("NonUTF8 staged library entry"))
                })
                .collect::<io::Result<std::collections::BTreeSet<_>>>()?;
            if expected != actual {
                return Err(invalid("Staged library contains uncaptured objects"));
            }
            sync_directory(path)?;
        }
        for (file, path, identity, entry) in &pinned {
            identity.check(path)?;
            let m = file.metadata()?;
            if m.is_dir() != entry.directory
                || (!entry.directory && (!m.is_file() || m.len() != 0 || m.nlink() != 1))
                || m.uid() != entry.uid
                || m.gid() != entry.gid
                || m.mode() & 0o7777 != entry.mode
            {
                return Err(invalid("Staged message catalog carrier changed"));
            }
            let attrs = file
                .list_xattr()?
                .map(|key| {
                    let key = key
                        .into_string()
                        .map_err(|_| invalid("NonUTF8 staged attribute"))?;
                    let value = file
                        .get_xattr(&key)?
                        .ok_or_else(|| invalid("Staged attribute disappeared"))?;
                    Ok((key, value))
                })
                .collect::<io::Result<BTreeMap<_, _>>>()?;
            if attrs != entry.attributes {
                return Err(invalid("Staged message catalog metadata changed"));
            }
            if spool {
                validate_restored_catalog_object(path, true)?;
            } else {
                validate_restored_message_object(path)?;
            }
            if !crate::auth::check_authority_for_identity(
                path,
                &context.identity,
                crate::auth::L400Authority::All,
            )
            .map_err(invalid)?
            {
                return Err(invalid(
                    "Current *ALL required by restored message catalog authorities",
                ));
            }
            file.sync_all()?;
        }
        if spool {
            let expected = pinned
                .iter()
                .filter(|(_, path, _, _)| path.parent() == Some(stage.as_path()))
                .map(|(_, path, _, _)| path.file_name().unwrap().to_owned())
                .chain(std::iter::once(std::ffi::OsString::from("spool")))
                .collect::<std::collections::BTreeSet<_>>();
            let actual = fs::read_dir(&stage)?
                .map(|entry| entry.map(|e| e.file_name()))
                .collect::<io::Result<std::collections::BTreeSet<_>>>()?;
            if actual != expected {
                return Err(invalid("Staged spool catalog contains uncaptured material"));
            }
        }
        let command = if spool {
            "RSTSPOOL"
        } else if !libraries.is_empty() {
            "RSTMSGLIB"
        } else if files.iter().any(|entry| {
            entry.attributes.get("user.l400.objtype").map(Vec::as_slice) == Some(b"*MSGQ")
        }) {
            "RSTMSGQ"
        } else {
            "RSTMSGF"
        };
        // .messages is last. An interrupted intent blocks normal startup until reviewed.
        commit(root, command, actions)
    })();
    let recovery_pending = pending(root)?;
    if !recovery_pending && stage.exists() {
        if spool {
            // A failed spool import can contain material the operator must
            // inspect. Move it out of the automatic orphan-cleanup namespace.
            if result.is_ok() && fs::read_dir(&stage)?.next().is_none() {
                fs::remove_dir(&stage)?;
            } else {
                use std::os::unix::ffi::OsStrExt;
                let retained = root.join(format!(
                    ".spool-restore-uncommitted-{}",
                    stage.file_name().unwrap().to_string_lossy()
                ));
                let from = std::ffi::CString::new(stage.as_os_str().as_bytes()).map_err(invalid)?;
                let to =
                    std::ffi::CString::new(retained.as_os_str().as_bytes()).map_err(invalid)?;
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
                    return Err(invalid(format!(
                        "Spool catalog staging preserved at {}; quarantine rename failed: {}",
                        stage.display(),
                        io::Error::last_os_error()
                    )));
                }
                sync_directory(&parent)
                    .and_then(|_| sync_directory(root))
                    .map_err(|error| {
                        invalid(format!(
                            "Spool staging preserved at {}; quarantine sync uncertain: {error}",
                            retained.display()
                        ))
                    })?;
                return Err(invalid(format!(
                    "Spool restore {} ; staging preserved at {}. Inspect before retry",
                    result.as_ref().err().map_or_else(
                        || "published with unexpected residual staging".into(),
                        ToString::to_string
                    ),
                    retained.display()
                )));
            }
        } else {
            fs::remove_dir_all(&stage)?;
        }
        sync_directory(&parent)?;
    }
    result.map_err(|error| {
        if recovery_pending {
            invalid(format!(
                "{} restore intent retained. {RETAINED_CATALOG} Catalog staging {}: {error}",
                if spool { "Spool" } else { "Message" },
                stage.display()
            ))
        } else {
            error
        }
    })
}

/// Publish an entire validated SRC generation as one private catalog object.
/// The caller holds the catalog write lock; sources are revalidated before Move.
pub(crate) fn copy_source_file(root: &Path, source: &Path, destination: &Path) -> io::Result<()> {
    use std::{io::Write, os::unix::fs::DirBuilderExt};
    let project = super::source::catalog::snapshot(source).map_err(invalid)?;
    let destination = resolve(root, &relative(root, destination)?)?;
    if fs::symlink_metadata(&destination).is_ok() {
        return Err(invalid("Source copy destination already exists"));
    }
    let library = destination
        .parent()
        .and_then(Path::file_name)
        .and_then(|n| n.to_str())
        .ok_or_else(|| invalid("Missing copy destination library"))?;
    super::catalog::library_authority(library, crate::auth::L400Authority::Change)
        .map_err(invalid)?;
    let stage = root.join(STAGE).join(random_id()?);
    fs::DirBuilder::new().mode(0o700).create(&stage)?;
    let target = stage.join("source");
    let result = (|| {
        fs::DirBuilder::new().mode(0o700).create(&target)?;
        crate::object::catalog_object(&target, "*FILE", Some("SRC"), Some(&project.text))
            .map_err(invalid)?;
        crate::auth::set_object_authorities(
            &target,
            &[("*PUBLIC".into(), crate::auth::L400Authority::Exclude)].into(),
        )
        .map_err(invalid)?;
        for member in &project.members {
            let mut output = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(target.join(&member.name))?;
            output.write_all(member.content.as_bytes())?;
            for (key, value) in &member.attributes {
                xattr::FileExt::set_xattr(&output, key, value)?;
            }
            output.sync_all()?;
        }
        sync_directory(&target)?;
        sync_directory(&stage)?;
        sync_directory(&root.join(STAGE))?;
        project.revalidate().map_err(invalid)?;
        super::catalog::library_authority(library, crate::auth::L400Authority::Change)
            .map_err(invalid)?;
        commit(
            root,
            "CPYOBJ",
            vec![Action::Move {
                from: relative(root, &target)?,
                to: relative(root, &destination)?,
                identity: Identity::read(&target)?,
            }],
        )
    })();
    if !pending(root)? && stage.exists() {
        fs::remove_dir_all(&stage)?;
        sync_directory(&root.join(STAGE))?;
    }
    result
}

/// Publish a private synthetic OUTQ as one recoverable namespace operation.
/// The caller holds the catalog write lock.
pub(crate) fn create_output_queue(root: &Path, destination: &Path, text: &str) -> io::Result<()> {
    create_catalog_payload(root, destination, "*OUTQ", "OUTQ", text, b"", "CRTOUTQ")
}

pub(crate) fn create_catalog_payload(
    root: &Path,
    destination: &Path,
    kind: &str,
    attribute: &str,
    text: &str,
    payload: &[u8],
    command: &str,
) -> io::Result<()> {
    let prepared = prepublication::Payload::prepare(
        root,
        destination,
        kind,
        attribute,
        text,
        payload,
        command,
    )?;
    if fs::symlink_metadata(destination).is_ok() {
        return Err(invalid("Catalog object already exists"));
    }
    let stage = root.join(STAGE).join(random_id()?);
    fs::create_dir(&stage)?;
    let target = stage.join("outq");
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&target)?;
    use std::io::Write;
    file.write_all(prepared.bytes)?;
    crate::object::catalog_object(
        &target,
        prepared.kind,
        Some(prepared.attribute),
        Some(prepared.text),
    )
    .map_err(invalid)?;
    crate::auth::set_object_authorities(
        &target,
        &[("*PUBLIC".into(), crate::auth::L400Authority::Exclude)].into(),
    )
    .map_err(invalid)?;
    file.sync_all()?;
    sync_directory(&stage)?;
    sync_directory(&root.join(STAGE))?;
    commit(
        root,
        prepared.command,
        vec![Action::Move {
            from: relative(root, &target)?,
            to: prepared.destination,
            identity: Identity::read(&target)?,
        }],
    )?;
    fs::remove_dir(stage)?;
    sync_directory(&root.join(STAGE))
}

/// Publish a validated typed data area as a new private authority boundary.
/// The caller holds the catalog lock and has authorized both libraries.
pub(crate) fn copy_data_area(root: &Path, source: &Path, destination: &Path) -> io::Result<()> {
    let snapshot = super::data_area::catalog::snapshot(source).map_err(invalid)?;
    create_payload_object(
        root,
        destination,
        &snapshot.text,
        &snapshot.payload,
        ("*DTAARA", super::data_area::VALUE_ATTR, "CPYOBJ"),
    )
}

/// Preserve the exact validated message catalog as a new private object.
pub(crate) fn copy_message_file(root: &Path, source: &Path, destination: &Path) -> io::Result<()> {
    let snapshot = super::message_file::catalog::snapshot(source).map_err(invalid)?;
    create_payload_object(
        root,
        destination,
        &snapshot.text,
        &snapshot.payload,
        ("*MSGF", super::message_file::VALUE_ATTR, "CPYOBJ"),
    )
}

pub(crate) fn create_data_area(
    root: &Path,
    destination: &Path,
    text: &str,
    value: &[u8],
) -> io::Result<()> {
    create_payload_object(
        root,
        destination,
        text,
        value,
        ("*DTAARA", super::data_area::VALUE_ATTR, "CRTDTAARA"),
    )
}

pub(crate) fn create_message_file(
    root: &Path,
    destination: &Path,
    text: &str,
    value: &[u8],
) -> io::Result<()> {
    create_payload_object(
        root,
        destination,
        text,
        value,
        ("*MSGF", super::message_file::VALUE_ATTR, "CRTMSGF"),
    )
}

fn create_payload_object(
    root: &Path,
    destination: &Path,
    text: &str,
    value: &[u8],
    contract: (&str, &str, &str),
) -> io::Result<()> {
    let (kind, attribute, command) = contract;
    if fs::symlink_metadata(destination).is_ok() {
        return Err(invalid("Object already exists"));
    }
    let stage = root.join(STAGE).join(random_id()?);
    fs::create_dir(&stage)?;
    let target = stage.join("area");
    let file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&target)?;
    crate::object::catalog_object(&target, kind, None, Some(text)).map_err(invalid)?;
    crate::auth::set_object_authorities(
        &target,
        &[("*PUBLIC".into(), crate::auth::L400Authority::Exclude)].into(),
    )
    .map_err(invalid)?;
    xattr::set(&target, attribute, value)?;
    file.sync_all()?;
    sync_directory(&stage)?;
    sync_directory(&root.join(STAGE))?;
    commit(
        root,
        command,
        vec![Action::Move {
            from: relative(root, &target)?,
            to: relative(root, destination)?,
            identity: Identity::read(&target)?,
        }],
    )?;
    fs::remove_dir(stage)?;
    sync_directory(&root.join(STAGE))
}

pub(crate) struct SourceMemberMetadata<'a> {
    pub source_type: &'a str,
    pub text: &'a str,
    pub records: Option<&'a [u8]>,
}
/// Caller holds the exclusive catalog lock and has checked the expected revision.
pub(crate) fn write_source_member(
    root: &Path,
    destination: &Path,
    content: &str,
    metadata: &SourceMemberMetadata<'_>,
    replacing: bool,
    command: &str,
) -> io::Result<()> {
    use std::io::Write;
    if !replacing && fs::symlink_metadata(destination).is_ok() {
        return Err(invalid("Member already exists"));
    }
    let stage = root.join(STAGE).join(random_id()?);
    fs::create_dir(&stage)?;
    let target = stage.join("new");
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&target)?;
    file.write_all(content.as_bytes())?;
    xattr::set(
        &target,
        "user.l400.srctype",
        metadata.source_type.as_bytes(),
    )?;
    xattr::set(&target, "user.l400.text", metadata.text.as_bytes())?;
    if let Some(records) = metadata.records {
        xattr::set(&target, super::source::records::ATTRIBUTE, records)?;
    }
    file.sync_all()?;
    sync_directory(&stage)?;
    sync_directory(&root.join(STAGE))?;
    let mut actions = Vec::new();
    if replacing {
        actions.push(Action::Move {
            from: relative(root, destination)?,
            to: relative(root, &stage.join("old"))?,
            identity: Identity::read(destination)?,
        });
    }
    actions.push(Action::Move {
        from: relative(root, &target)?,
        to: relative(root, destination)?,
        identity: Identity::read(&target)?,
    });
    // Keep the old generation until publication is durably checkpointed.
    if replacing {
        actions.push(Action::Remove {
            path: relative(root, &stage.join("old"))?,
            identity: Identity::read(destination)?,
        });
    }
    let result = commit(root, command, actions);
    if !pending(root)? {
        fs::remove_dir_all(stage)?;
        sync_directory(&root.join(STAGE))?;
    }
    result
}

/// Journal the removal before making the member unreachable.
pub(crate) fn remove_source_member(root: &Path, path: &Path, command: &str) -> io::Result<()> {
    let stage = root.join(STAGE).join(random_id()?);
    fs::create_dir(&stage)?;
    sync_directory(&root.join(STAGE))?;
    let old = stage.join("old");
    let identity = Identity::read(path)?;
    let result = commit(
        root,
        command,
        vec![
            Action::Move {
                from: relative(root, path)?,
                to: relative(root, &old)?,
                identity: identity.clone(),
            },
            Action::Remove {
                path: relative(root, &old)?,
                identity,
            },
        ],
    );
    if !pending(root)? {
        fs::remove_dir_all(stage)?;
        sync_directory(&root.join(STAGE))?;
    }
    result
}

#[cfg(test)]
mod tests {
    #[test]
    fn program_copy_mode_removes_special_bits_without_adding_permissions() {
        for (source, expected) in [
            (0o106755, 0o755),
            (0o7777, 0o777),
            (0o1760, 0o760),
            (0o640, 0o640),
            (0, 0),
        ] {
            assert_eq!(super::copied_program_mode(source), expected);
        }
    }

    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn pending_move() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let root = tempfile::tempdir().unwrap();
        recover(root.path()).unwrap();
        let source = root.path().join("BEFORE");
        fs::write(&source, b"synthetic journal payload").unwrap();
        let operation = journal(
            root.path(),
            vec![Action::Move {
                from: "BEFORE".into(),
                to: "AFTER".into(),
                identity: Identity::read(&source).unwrap(),
            }],
        );
        let record = root
            .path()
            .join(PENDING)
            .join(format!("{}.json", operation.id));
        (root, record, source)
    }

    #[test]
    fn nonprivate_intent_is_rejected_before_effect_without_permission_repair() {
        for mode in [0o644, 0o660, 0o604] {
            let (root, record, source) = pending_move();
            let bytes = fs::read(&record).unwrap();
            fs::set_permissions(&record, fs::Permissions::from_mode(mode)).unwrap();
            assert!(recover(root.path()).is_err());
            assert!(source.exists());
            assert!(!root.path().join("AFTER").exists());
            assert_eq!(fs::read(&record).unwrap(), bytes);
            assert_eq!(fs::metadata(&record).unwrap().mode() & 0o777, mode);
            assert_eq!(fs::read_dir(root.path().join(AUDIT)).unwrap().count(), 0);
            // Only the fixture deliberately restores the known original mode.
            fs::set_permissions(&record, fs::Permissions::from_mode(0o600)).unwrap();
            recover(root.path()).unwrap();
            assert_eq!(
                fs::read(root.path().join("AFTER")).unwrap(),
                b"synthetic journal payload"
            );
        }
    }

    #[test]
    fn aliased_intent_is_preserved_without_replaying_catalog_changes() {
        let (root, record, source) = pending_move();
        let alias = root.path().join("INTENT_ALIAS");
        fs::hard_link(&record, &alias).unwrap();
        let bytes = fs::read(&record).unwrap();
        assert!(recover(root.path()).is_err());
        assert!(source.exists());
        assert!(!root.path().join("AFTER").exists());
        assert_eq!(fs::read(&record).unwrap(), bytes);
        assert_eq!(fs::read(&alias).unwrap(), bytes);
        fs::remove_file(alias).unwrap();
        recover(root.path()).unwrap();
        assert_eq!(
            fs::read(root.path().join("AFTER")).unwrap(),
            b"synthetic journal payload"
        );
    }

    #[test]
    fn recovery_record_accepts_exact_byte_limit_but_rejects_extra_whitespace() {
        let (root, record, source) = pending_move();
        let mut bytes = fs::read(&record).unwrap();
        bytes.resize(MAX_RECOVERY_BYTES as usize, b' ');
        fs::write(&record, &bytes).unwrap();
        assert_eq!(read_operation(&record).unwrap().version, 1);
        bytes.push(b' ');
        fs::write(&record, &bytes).unwrap();
        assert!(recover(root.path()).is_err());
        assert!(source.exists());
        assert_eq!(fs::read(&record).unwrap(), bytes);
    }

    #[test]
    fn descriptor_validation_rejects_fifo_without_waiting_for_a_writer() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("FIFO");
        use std::os::unix::ffi::OsStrExt;
        let name = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
        assert!(read_operation(&path).is_err());
        assert_eq!(
            fs::metadata(path).unwrap().mode() & libc::S_IFMT,
            libc::S_IFIFO
        );
    }

    pub(super) fn journal(root: &Path, actions: Vec<Action>) -> Operation {
        let operation = Operation {
            version: 1,
            id: "0123456789abcdef0123456789abcdef".into(),
            actor_uid: 1234,
            profile: "TEST".into(),
            job: "job".into(),
            command: "TEST".into(),
            recorded_at: 1,
            next: 0,
            actions,
        };
        crate::persistence::atomic_write(
            &root.join(PENDING).join(format!("{}.json", operation.id)),
            &serde_json::to_vec(&operation).unwrap(),
            0o600,
        )
        .unwrap();
        operation
    }
    #[test]
    fn batch_namespace_journal_recovery_never_registers_or_repeats_effects() {
        for kind in ["*JOBQ", "*SBSD", "*MSGQ"] {
            for deleting in [false, true] {
                for applied_before_recovery in [false, true] {
                    let root = tempfile::tempdir().unwrap();
                    recover(root.path()).unwrap();
                    fs::create_dir(root.path().join("QSYS")).unwrap();
                    let path = root.path().join("QSYS/RECOVER");
                    let stage = root.path().join(STAGE).join("batch");
                    let source = if deleting { &path } else { &stage };
                    fs::write(source, b"").unwrap();
                    xattr::set(source, "user.l400.objtype", kind.as_bytes()).unwrap();
                    xattr::set(source, ID_ATTR, b"persistent-recovery-id").unwrap();
                    let action = if deleting {
                        Action::Remove {
                            path: "QSYS/RECOVER".into(),
                            identity: Identity::read(source).unwrap(),
                        }
                    } else {
                        Action::Move {
                            from: relative(root.path(), source).unwrap(),
                            to: "QSYS/RECOVER".into(),
                            identity: Identity::read(source).unwrap(),
                        }
                    };
                    journal(root.path(), vec![action.clone()]);
                    if applied_before_recovery {
                        apply(root.path(), &action).unwrap();
                    }
                    recover(root.path()).unwrap();
                    recover(root.path()).unwrap();
                    assert_eq!(path.exists(), !deleting);
                    if !deleting {
                        assert_eq!(object_id(&path).unwrap(), "persistent-recovery-id");
                    }
                    assert!(!pending(root.path()).unwrap());
                    assert_eq!(fs::read_dir(root.path().join(AUDIT)).unwrap().count(), 1);
                    let _manager = crate::service::batch::Manager::open(root.path()).unwrap();
                    let snapshot: crate::scheduler::Snapshot = serde_json::from_slice(
                        &fs::read(root.path().join(".scheduler/state.json")).unwrap(),
                    )
                    .unwrap();
                    assert!(!snapshot.queues.contains_key("RECOVER"));
                    assert!(!snapshot.subsystems.contains_key("RECOVER"));
                }
            }
        }
    }
    #[test]
    fn empty_library_removal_cannot_descend_or_adopt_a_replacement() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("REVIEW");
        fs::create_dir(&dir).unwrap();
        xattr::set(&dir, "user.l400.objtype", b"*LIB").unwrap();
        xattr::set(&dir, ID_ATTR, b"reviewed").unwrap();
        let action = Action::RemoveEmptyLibrary {
            path: "REVIEW".into(),
            identity: Identity::read(&dir).unwrap(),
            object_id: "reviewed".into(),
        };
        let hidden = dir.join(".keep");
        fs::write(&hidden, b"retain").unwrap();
        assert!(apply(root.path(), &action).is_err());
        assert_eq!(fs::read(&hidden).unwrap(), b"retain");
        fs::remove_file(hidden).unwrap();
        let original = File::open(&dir).unwrap();
        apply(root.path(), &action).unwrap();
        apply(root.path(), &action).unwrap();
        fs::create_dir(&dir).unwrap();
        xattr::set(&dir, "user.l400.objtype", b"*LIB").unwrap();
        xattr::set(&dir, ID_ATTR, b"reviewed").unwrap();
        assert!(apply(root.path(), &action).is_err());
        assert_ne!(
            original.metadata().unwrap().ino(),
            dir.metadata().unwrap().ino()
        );
    }

    #[test]
    fn outq_staging_recovers_published_move_without_replacing_identity() {
        let root = tempfile::tempdir().unwrap();
        recover(root.path()).unwrap();
        fs::create_dir(root.path().join("QSYS")).unwrap();
        let stage = root.path().join(STAGE).join("outq");
        fs::write(&stage, b"").unwrap();
        xattr::set(&stage, "user.l400.objtype", b"*OUTQ").unwrap();
        xattr::set(&stage, ID_ATTR, b"recovery-outq-id").unwrap();
        let action = Action::Move {
            from: relative(root.path(), &stage).unwrap(),
            to: "QSYS/RECOVERQ".into(),
            identity: Identity::read(&stage).unwrap(),
        };
        journal(root.path(), vec![action.clone()]);
        apply(root.path(), &action).unwrap();
        recover(root.path()).unwrap();
        recover(root.path()).unwrap();
        assert_eq!(
            object_id(&root.path().join("QSYS/RECOVERQ")).unwrap(),
            "recovery-outq-id"
        );
        assert!(!pending(root.path()).unwrap());
        assert_eq!(fs::read_dir(root.path().join(AUDIT)).unwrap().count(), 1);
    }
    #[test]
    fn outq_rename_journal_recovers_before_or_after_move_without_adopting_other_target() {
        for moved in [false, true] {
            let root = tempfile::tempdir().unwrap();
            recover(root.path()).unwrap();
            fs::create_dir(root.path().join("QSYS")).unwrap();
            let from = root.path().join("QSYS/OLDQ");
            let to = root.path().join("QSYS/NEWQ");
            fs::write(&from, []).unwrap();
            xattr::set(&from, "user.l400.objtype", b"*OUTQ").unwrap();
            xattr::set(&from, ID_ATTR, b"rename-outq-id").unwrap();
            xattr::set(&from, "user.l400.auth", b"*PUBLIC:*EXCLUDE").unwrap();
            let action = Action::Move {
                from: "QSYS/OLDQ".into(),
                to: "QSYS/NEWQ".into(),
                identity: Identity::read(&from).unwrap(),
            };
            journal(root.path(), vec![action.clone()]);
            if moved {
                apply(root.path(), &action).unwrap();
            }
            recover(root.path()).unwrap();
            recover(root.path()).unwrap();
            assert!(!from.exists());
            assert_eq!(object_id(&to).unwrap(), "rename-outq-id");
            assert_eq!(
                xattr::get(&to, "user.l400.auth").unwrap().unwrap(),
                b"*PUBLIC:*EXCLUDE"
            );
            assert!(!pending(root.path()).unwrap());
        }
        let root = tempfile::tempdir().unwrap();
        recover(root.path()).unwrap();
        fs::create_dir(root.path().join("QSYS")).unwrap();
        let from = root.path().join("QSYS/OLDQ");
        let to = root.path().join("QSYS/NEWQ");
        fs::write(&from, []).unwrap();
        xattr::set(&from, "user.l400.objtype", b"*OUTQ").unwrap();
        xattr::set(&from, ID_ATTR, b"original-outq").unwrap();
        journal(
            root.path(),
            vec![Action::Move {
                from: "QSYS/OLDQ".into(),
                to: "QSYS/NEWQ".into(),
                identity: Identity::read(&from).unwrap(),
            }],
        );
        fs::write(&to, b"other target").unwrap();
        assert!(recover(root.path()).is_err());
        assert!(pending(root.path()).unwrap());
        assert!(from.exists());
        assert_eq!(fs::read(to).unwrap(), b"other target");
    }
    #[test]
    fn restart_finishes_partially_written_attributes() {
        let root = tempfile::tempdir().unwrap();
        recover(root.path()).unwrap();
        let path = root.path().join("OBJECT");
        fs::write(&path, b"unchanged payload").unwrap();
        let values = [
            ("user.l400.auth".into(), Some(b"*PUBLIC:*EXCLUDE".to_vec())),
            (
                "user.l400.auth.manifest".into(),
                Some(b"complete manifest".to_vec()),
            ),
        ]
        .into();
        journal(
            root.path(),
            vec![Action::Attributes {
                path: "OBJECT".into(),
                identity: Identity::read(&path).unwrap(),
                values,
                before: BTreeMap::new(),
            }],
        );
        xattr::set(&path, "user.l400.auth", b"*PUBLIC:*EXCLUDE").unwrap();
        recover(root.path()).unwrap();
        assert_eq!(
            xattr::get(&path, "user.l400.auth.manifest")
                .unwrap()
                .unwrap(),
            b"complete manifest"
        );
        assert!(!pending(root.path()).unwrap());
        assert_eq!(fs::read(path).unwrap(), b"unchanged payload");
        assert_eq!(fs::read_dir(root.path().join(AUDIT)).unwrap().count(), 1);
        recover(root.path()).unwrap();
        assert_eq!(fs::read_dir(root.path().join(AUDIT)).unwrap().count(), 1);
    }
    #[test]
    fn restart_recognizes_rename_before_checkpoint() {
        let root = tempfile::tempdir().unwrap();
        recover(root.path()).unwrap();
        let from = root.path().join("BEFORE");
        fs::write(&from, b"data").unwrap();
        let action = Action::Move {
            from: "BEFORE".into(),
            to: "AFTER".into(),
            identity: Identity::read(&from).unwrap(),
        };
        journal(root.path(), vec![action.clone()]);
        apply(root.path(), &action).unwrap();
        recover(root.path()).unwrap();
        assert!(!from.exists());
        assert_eq!(fs::read(root.path().join("AFTER")).unwrap(), b"data");
    }
    #[test]
    fn restart_finishes_deletion_after_namespace_removal() {
        let root = tempfile::tempdir().unwrap();
        recover(root.path()).unwrap();
        let trash = root.path().join(".l400-trash-test");
        fs::create_dir(&trash).unwrap();
        fs::write(trash.join("REMAINING"), b"data").unwrap();
        journal(
            root.path(),
            vec![Action::Remove {
                path: ".l400-trash-test".into(),
                identity: Identity::read(&trash).unwrap(),
            }],
        );
        recover(root.path()).unwrap();
        assert!(!trash.exists());
    }
    #[test]
    fn recovery_refuses_destination_collision_and_changed_identity() {
        let root = tempfile::tempdir().unwrap();
        recover(root.path()).unwrap();
        fs::write(root.path().join("BEFORE"), b"original").unwrap();
        fs::write(root.path().join("AFTER"), b"other").unwrap();
        journal(
            root.path(),
            vec![Action::Move {
                from: "BEFORE".into(),
                to: "AFTER".into(),
                identity: Identity::read(&root.path().join("BEFORE")).unwrap(),
            }],
        );
        assert!(recover(root.path()).is_err());
        assert_eq!(fs::read(root.path().join("AFTER")).unwrap(), b"other");
        assert!(pending(root.path()).unwrap());
        fs::rename(root.path().join("BEFORE"), root.path().join("ORIGINAL")).unwrap();
        fs::write(root.path().join("BEFORE"), b"replacement").unwrap();
        fs::remove_file(root.path().join("AFTER")).unwrap();
        assert!(recover(root.path()).is_err());
        assert_eq!(
            fs::read(root.path().join("BEFORE")).unwrap(),
            b"replacement"
        );
    }
    #[test]
    fn recovery_rejects_symlinks_and_cleans_unpublished_staging() {
        let root = tempfile::tempdir().unwrap();
        recover(root.path()).unwrap();
        let stage = root
            .path()
            .join(STAGE)
            .join("0123456789abcdef0123456789abcdef");
        fs::create_dir(&stage).unwrap();
        fs::write(stage.join("partial"), b"data").unwrap();
        recover(root.path()).unwrap();
        assert!(!stage.exists());
        let outside = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), root.path().join("LINK")).unwrap();
        assert!(resolve(root.path(), Path::new("LINK/FILE")).is_err());
        assert!(resolve(root.path(), Path::new("../FILE")).is_err());
    }
}

#[cfg(test)]
mod source_recovery_tests {
    use super::tests::journal;
    use super::*;
    #[test]
    fn interrupted_member_removal_finishes_without_touching_other_members() {
        for completed in 0usize..=2 {
            let root = tempfile::tempdir().unwrap();
            recover(root.path()).unwrap();
            let id = "0123456789abcdef0123456789abcdef";
            let stage = root.path().join(STAGE).join(id);
            fs::create_dir(&stage).unwrap();
            let member = root.path().join("ONE");
            let kept = root.path().join("KEEP");
            let old = stage.join("old");
            fs::write(&member, "removed").unwrap();
            fs::write(&kept, "retained").unwrap();
            let identity = Identity::read(&member).unwrap();
            let actions = vec![
                Action::Move {
                    from: "ONE".into(),
                    to: relative(root.path(), &old).unwrap(),
                    identity: identity.clone(),
                },
                Action::Remove {
                    path: relative(root.path(), &old).unwrap(),
                    identity,
                },
            ];
            for action in &actions[..completed] {
                apply(root.path(), action).unwrap();
            }
            let operation = Operation {
                version: 1,
                id: id.into(),
                actor_uid: 0,
                profile: "TEST".into(),
                job: "test".into(),
                command: "RMVM".into(),
                recorded_at: 1,
                next: completed.saturating_sub(1),
                actions,
            };
            fs::write(
                root.path().join(PENDING).join(format!("{id}.json")),
                serde_json::to_vec(&operation).unwrap(),
            )
            .unwrap();
            recover(root.path()).unwrap();
            recover(root.path()).unwrap();
            assert!(!member.exists());
            assert_eq!(fs::read_to_string(&kept).unwrap(), "retained");
            assert!(!pending(root.path()).unwrap());
        }
    }
    #[test]
    fn interrupted_source_replacement_rolls_forward_at_every_boundary() {
        for completed in 0usize..=3 {
            let root = tempfile::tempdir().unwrap();
            recover(root.path()).unwrap();
            let name = "0123456789abcdef0123456789abcdef";
            let stage = root.path().join(STAGE).join(name);
            fs::create_dir(&stage).unwrap();
            let member = root.path().join("MEMBER");
            let fresh = stage.join("new");
            let old = stage.join("old");
            fs::write(&member, "old source").unwrap();
            fs::write(&fresh, "new source á\n").unwrap();
            let old_records = super::super::source::records::Records::unknown("old source")
                .encode("old source")
                .unwrap();
            let new_records = super::super::source::records::Records::unknown("")
                .updated("", "new source á\n", 20261020)
                .unwrap()
                .encode("new source á\n")
                .unwrap();
            xattr::set(
                &member,
                super::super::source::records::ATTRIBUTE,
                &old_records,
            )
            .unwrap();
            xattr::set(
                &fresh,
                super::super::source::records::ATTRIBUTE,
                &new_records,
            )
            .unwrap();
            let old_id = Identity::read(&member).unwrap();
            let actions = vec![
                Action::Move {
                    from: relative(root.path(), &member).unwrap(),
                    to: relative(root.path(), &old).unwrap(),
                    identity: old_id.clone(),
                },
                Action::Move {
                    from: relative(root.path(), &fresh).unwrap(),
                    to: relative(root.path(), &member).unwrap(),
                    identity: Identity::read(&fresh).unwrap(),
                },
                Action::Remove {
                    path: relative(root.path(), &old).unwrap(),
                    identity: old_id,
                },
            ];
            for action in &actions[..completed] {
                apply(root.path(), action).unwrap();
            }
            let operation = Operation {
                version: 1,
                id: name.into(),
                actor_uid: 0,
                profile: "TEST".into(),
                job: "test".into(),
                command: "L400SRC".into(),
                recorded_at: 1,
                next: completed.saturating_sub(1),
                actions,
            };
            fs::write(
                root.path().join(PENDING).join(format!("{name}.json")),
                serde_json::to_vec(&operation).unwrap(),
            )
            .unwrap();
            recover(root.path()).unwrap();
            recover(root.path()).unwrap();
            assert_eq!(fs::read_to_string(&member).unwrap(), "new source á\n");
            assert_eq!(
                xattr::get(&member, super::super::source::records::ATTRIBUTE)
                    .unwrap()
                    .unwrap(),
                new_records
            );
            super::super::source::records::Records::decode("new source á\n", &new_records).unwrap();
            assert!(!pending(root.path()).unwrap());
            assert_eq!(fs::read_dir(root.path().join(STAGE)).unwrap().count(), 0);
            assert_eq!(fs::read_dir(root.path().join(AUDIT)).unwrap().count(), 1);
        }
    }
    #[test]
    fn registered_outq_recovers_namespace_and_snapshot_at_each_uncheckpointed_boundary() {
        // Parallel test process creation can inherit another fixture's flock
        // until exec. Run the complete recovery assertions in their own process.
        if crate::isolated_process_test(
            "service::filesystem::source_recovery_tests::registered_outq_recovers_namespace_and_snapshot_at_each_uncheckpointed_boundary",
        ) {
            return;
        }
        for boundary in 0..=3 {
            let root = tempfile::tempdir().unwrap();
            recover(root.path()).unwrap();
            fs::create_dir(root.path().join("QSYS")).unwrap();
            let from = root.path().join("QSYS/OLDQ");
            let to = root.path().join("QSYS/NEWQ");
            fs::write(&from, []).unwrap();
            xattr::set(&from, "user.l400.objtype", b"*OUTQ").unwrap();
            xattr::set(&from, ID_ATTR, b"registered-id").unwrap();
            let previous = crate::spool::QueueRef {
                object_id: "registered-id".into(),
                library: "QSYS".into(),
                name: "OLDQ".into(),
            };
            let next = crate::spool::QueueRef {
                name: "NEWQ".into(),
                ..previous.clone()
            };
            let mut store = crate::spool::Store::open(&root.path().join(".spool")).unwrap();
            store.hold_queue(previous.clone(), true).unwrap();
            let (before_hash, after_hash) = store.prepare_queue_rename(&previous, &next).unwrap();
            let mut actions = movement_actions(root.path(), &from, Some(&to)).unwrap();
            actions.push(Action::SpoolQueueRename {
                path: "QSYS/NEWQ".into(),
                identity: Identity::read(&from).unwrap(),
                spool_identity: Identity::read(&root.path().join(".spool")).unwrap(),
                previous: previous.clone(),
                next: next.clone(),
                before_hash,
                after_hash,
            });
            journal(root.path(), actions.clone());
            for action in actions.iter().take(boundary) {
                apply_using(root.path(), action, Some(&mut store)).unwrap();
            }
            drop(store);
            recover(root.path()).unwrap();
            recover(root.path()).unwrap();
            assert!(!from.exists());
            assert_eq!(object_id(&to).unwrap(), "registered-id");
            assert!(!pending(root.path()).unwrap());
            let store = crate::spool::Store::open(&root.path().join(".spool")).unwrap();
            assert_eq!(
                store.queue("registered-id").unwrap().unwrap().identity,
                next
            );
            assert!(store.queue("registered-id").unwrap().unwrap().held);
        }
    }
    #[test]
    fn registered_outq_recovery_refuses_snapshot_interference_and_preserves_pending_intent() {
        let root = tempfile::tempdir().unwrap();
        recover(root.path()).unwrap();
        fs::create_dir(root.path().join("QSYS")).unwrap();
        let from = root.path().join("QSYS/OLDQ");
        let to = root.path().join("QSYS/NEWQ");
        fs::write(&from, []).unwrap();
        xattr::set(&from, "user.l400.objtype", b"*OUTQ").unwrap();
        xattr::set(&from, ID_ATTR, b"registered-id").unwrap();
        let previous = crate::spool::QueueRef {
            object_id: "registered-id".into(),
            library: "QSYS".into(),
            name: "OLDQ".into(),
        };
        let next = crate::spool::QueueRef {
            name: "NEWQ".into(),
            ..previous.clone()
        };
        let mut store = crate::spool::Store::open(&root.path().join(".spool")).unwrap();
        store.hold_queue(previous.clone(), true).unwrap();
        let (before_hash, after_hash) = store.prepare_queue_rename(&previous, &next).unwrap();
        let mut actions = movement_actions(root.path(), &from, Some(&to)).unwrap();
        actions.push(Action::SpoolQueueRename {
            path: "QSYS/NEWQ".into(),
            identity: Identity::read(&from).unwrap(),
            spool_identity: Identity::read(&root.path().join(".spool")).unwrap(),
            previous: previous.clone(),
            next,
            before_hash,
            after_hash,
        });
        journal(root.path(), actions);
        store.hold_queue(previous, false).unwrap();
        let before = fs::read(root.path().join(".spool/state.json")).unwrap();
        drop(store);
        assert!(recover(root.path()).is_err());
        assert!(pending(root.path()).unwrap());
        assert_eq!(
            fs::read(root.path().join(".spool/state.json")).unwrap(),
            before
        );
        assert_eq!(object_id(&to).unwrap(), "registered-id");
    }
}

#[cfg(test)]
mod data_area_copy_recovery_tests {
    use super::*;

    #[test]
    fn copy_journal_recovers_exact_typed_payload_at_both_publication_boundaries() {
        for definition in [
            "TYPE(*CHAR) LEN(8) VALUE(ABC)",
            "TYPE(*LGL) LEN(1) VALUE(1)",
            "TYPE(*DEC) LEN(18 2) VALUE(-9007199254740992.03)",
        ] {
            for published in [false, true] {
                let (root, context) = crate::service::data_area::tests::fixture();
                crate::context::with_context(&context, || {
                    crate::service::data_area::execute(
                        None,
                        "CRTDTAARA",
                        &format!("DTAARA(QGPL/ORIGINAL) {definition}"),
                    )
                    .unwrap();
                    let source = root.path().join("QGPL/ORIGINAL");
                    let destination = root.path().join("QGPL/COPY");
                    let original = crate::service::data_area::catalog::snapshot(&source).unwrap();
                    copy_data_area(root.path(), &source, &destination).unwrap();
                    let copied_id = object_id(&destination).unwrap();
                    let (audit, mut operation) = fs::read_dir(root.path().join(AUDIT))
                        .unwrap()
                        .find_map(|entry| {
                            let path = entry.unwrap().path();
                            let op: Operation =
                                serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
                            (op.command == "CPYOBJ").then_some((path, op))
                        })
                        .unwrap();
                    assert_eq!(operation.actions.len(), 1);
                    let Action::Move { from, .. } = &operation.actions[0] else {
                        panic!("Copy must journal publication");
                    };
                    let stage = root.path().join(from);
                    fs::create_dir_all(stage.parent().unwrap()).unwrap();
                    if !published {
                        fs::rename(&destination, &stage).unwrap();
                    }
                    fs::remove_file(audit).unwrap();
                    operation.next = 0; // A crash may precede the durable progress update.
                    crate::persistence::atomic_write(
                        &root
                            .path()
                            .join(PENDING)
                            .join(format!("{}.json", operation.id)),
                        &serde_json::to_vec(&operation).unwrap(),
                        0o600,
                    )
                    .unwrap();
                    recover(root.path()).unwrap();
                    recover(root.path()).unwrap();
                    let copied =
                        crate::service::data_area::catalog::snapshot(&destination).unwrap();
                    assert_eq!(copied.payload, original.payload);
                    assert_eq!(object_id(&destination).unwrap(), copied_id);
                    assert_ne!(copied_id, object_id(&source).unwrap());
                    assert_eq!(
                        crate::service::data_area::catalog::snapshot(&source)
                            .unwrap()
                            .payload,
                        original.payload
                    );
                    assert!(!pending(root.path()).unwrap());
                });
            }
        }
    }
}

#[cfg(test)]
mod message_file_copy_recovery_tests {
    use super::*;

    #[test]
    fn copy_journal_recovers_existing_message_formats_before_and_after_move() {
        for version in 1..=3 {
            for published in [false, true] {
                let (root, context) = crate::service::data_area::tests::fixture();
                crate::context::with_context(&context, || {
                    crate::service::message_file::execute(None, "CRTMSGF", "MSGF(QGPL/ORIGINAL)")
                        .unwrap();
                    let source = root.path().join("QGPL/ORIGINAL");
                    let destination = root.path().join("QGPL/COPY");
                    let payload=format!(r#"{{"version":{version},"definitions":[{{"id":"APP0001","kind":"*INFO","text":"retained"}}]}}"#).into_bytes();
                    xattr::set(&source, crate::service::message_file::VALUE_ATTR, &payload)
                        .unwrap();
                    copy_message_file(root.path(), &source, &destination).unwrap();
                    let copied_id = object_id(&destination).unwrap();
                    let (audit, mut operation) = fs::read_dir(root.path().join(AUDIT))
                        .unwrap()
                        .find_map(|entry| {
                            let path = entry.unwrap().path();
                            let operation: Operation =
                                serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
                            (operation.command == "CPYOBJ").then_some((path, operation))
                        })
                        .unwrap();
                    let [Action::Move { from, .. }] = operation.actions.as_slice() else {
                        panic!("Copy must journal a single publication")
                    };
                    let stage = root.path().join(from);
                    fs::create_dir_all(stage.parent().unwrap()).unwrap();
                    if !published {
                        fs::rename(&destination, &stage).unwrap();
                    }
                    fs::remove_file(audit).unwrap();
                    operation.next = 0;
                    crate::persistence::atomic_write(
                        &root
                            .path()
                            .join(PENDING)
                            .join(format!("{}.json", operation.id)),
                        &serde_json::to_vec(&operation).unwrap(),
                        0o600,
                    )
                    .unwrap();
                    recover(root.path()).unwrap();
                    recover(root.path()).unwrap();
                    assert_eq!(
                        crate::service::message_file::catalog::snapshot(&destination)
                            .unwrap()
                            .payload,
                        payload
                    );
                    assert_eq!(
                        crate::service::message_file::catalog::snapshot(&source)
                            .unwrap()
                            .payload,
                        payload
                    );
                    assert_eq!(object_id(&destination).unwrap(), copied_id);
                    assert_ne!(object_id(&source).unwrap(), copied_id);
                    assert!(!pending(root.path()).unwrap());
                });
            }
        }
    }
}

#[cfg(test)]
mod source_project_copy_recovery_tests {
    use super::*;

    #[test]
    fn whole_project_publication_recovers_before_and_after_one_move() {
        for published in [false, true] {
            let (root, context) = crate::service::data_area::tests::fixture();
            crate::context::with_context(&context, || {
                crate::service::source::execute(None, "CRTSRCPF", "FILE(QGPL/PROJECT)").unwrap();
                let source = root.path().join("QGPL/PROJECT");
                let destination = root.path().join("QGPL/CLONE");
                for (name, content) in [
                    ("APP.C", "#include \"VALUE.H\"\n"),
                    ("VALUE.H", "#define VALUE 3\n"),
                    ("RUNCL", "PGM\nENDPGM\n"),
                ] {
                    let mut f = fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .mode(0o600)
                        .open(source.join(name))
                        .unwrap();
                    std::io::Write::write_all(&mut f, content.as_bytes()).unwrap();
                }
                let before = crate::service::source::catalog::snapshot(&source).unwrap();
                copy_source_file(root.path(), &source, &destination).unwrap();
                let id = object_id(&destination).unwrap();
                let (audit, mut operation) = fs::read_dir(root.path().join(AUDIT))
                    .unwrap()
                    .find_map(|entry| {
                        let path = entry.unwrap().path();
                        let operation: Operation =
                            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
                        (operation.command == "CPYOBJ").then_some((path, operation))
                    })
                    .unwrap();
                let [Action::Move { from, .. }] = operation.actions.as_slice() else {
                    panic!("Whole project uses exactly one publication")
                };
                let stage = root.path().join(from);
                fs::create_dir_all(stage.parent().unwrap()).unwrap();
                if !published {
                    fs::rename(&destination, &stage).unwrap();
                }
                fs::remove_file(audit).unwrap();
                operation.next = 0;
                crate::persistence::atomic_write(
                    &root
                        .path()
                        .join(PENDING)
                        .join(format!("{}.json", operation.id)),
                    &serde_json::to_vec(&operation).unwrap(),
                    0o600,
                )
                .unwrap();
                recover(root.path()).unwrap();
                recover(root.path()).unwrap();
                let copied = crate::service::source::catalog::snapshot(&destination).unwrap();
                assert_eq!(copied.description, before.description);
                assert_eq!(copied.members.len(), 3);
                assert_eq!(object_id(&destination).unwrap(), id);
                assert_ne!(id, object_id(&source).unwrap());
                before.revalidate().unwrap();
                assert!(!pending(root.path()).unwrap());
            });
        }
    }
}

#[cfg(test)]
mod spool_restore_recovery_tests {
    use super::*;
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    use xattr::FileExt;

    fn fixture() -> (
        tempfile::TempDir,
        PathBuf,
        PathBuf,
        Vec<crate::component_backup::CatalogEntry>,
    ) {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("root");
        fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
        fs::DirBuilder::new()
            .mode(0o700)
            .create(root.join("QGPL"))
            .unwrap();
        let stage = root.join(".spool-restore-fixture");
        fs::DirBuilder::new().mode(0o700).create(&stage).unwrap();
        fs::write(stage.join("state.json"), b"synthetic pinned component").unwrap();
        let context = crate::context::ExecutionContext {
            identity: crate::identity::account_identity(unsafe { libc::geteuid() }, unsafe {
                libc::getegid()
            })
            .unwrap(),
            root: root.clone(),
            qtemp: root.join(".offline/QTEMP"),
            current_library: "QGPL".into(),
            library_list: vec!["QGPL".into()],
        };
        let files = crate::context::with_context(&context, || {
            ["ONE", "TWO"]
                .into_iter()
                .map(|name| {
                    let path = base.path().join(name);
                    fs::write(&path, []).unwrap();
                    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
                    crate::object::catalog_object(
                        &path,
                        "*OUTQ",
                        Some("OUTQ"),
                        Some("private fixture"),
                    )
                    .unwrap();
                    crate::auth::set_object_authorities(
                        &path,
                        &[("*PUBLIC".into(), crate::auth::L400Authority::Exclude)].into(),
                    )
                    .unwrap();
                    let file = fs::File::open(&path).unwrap();
                    crate::component_backup::CatalogEntry {
                        path: format!("QGPL/{name}"),
                        directory: false,
                        uid: unsafe { libc::geteuid() },
                        gid: unsafe { libc::getegid() },
                        mode: 0o600,
                        content: Some(
                            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
                                .into(),
                        ),
                        attributes: file
                            .list_xattr()
                            .unwrap()
                            .map(|key| {
                                (
                                    key.to_str().unwrap().to_owned(),
                                    file.get_xattr(&key).unwrap().unwrap(),
                                )
                            })
                            .collect(),
                    }
                })
                .collect()
        });
        (base, root, stage, files)
    }
    #[test]
    fn interrupted_spool_library_move_recovers_nested_queues_without_replacing_library() {
        let (_base, root, stage, mut files) = fixture();
        crate::service::with_component_restore_context(&root, || {
            crate::object::catalog_object(
                &root.join("QGPL"),
                "*LIB",
                Some("LIB"),
                Some("private library fixture"),
            )
            .map_err(invalid)?;
            crate::auth::set_object_authorities(
                &root.join("QGPL"),
                &[("*PUBLIC".into(), crate::auth::L400Authority::Exclude)].into(),
            )
            .map_err(invalid)
        })
        .unwrap();
        let directory = fs::File::open(root.join("QGPL")).unwrap();
        let entry = crate::component_backup::CatalogEntry {
            path: "QGPL".into(),
            directory: true,
            uid: unsafe { libc::geteuid() },
            gid: unsafe { libc::getegid() },
            mode: 0o700,
            content: None,
            attributes: directory
                .list_xattr()
                .unwrap()
                .map(|key| {
                    (
                        key.to_str().unwrap().to_owned(),
                        directory.get_xattr(&key).unwrap().unwrap(),
                    )
                })
                .collect(),
        };
        drop(directory);
        fs::remove_dir(root.join("QGPL")).unwrap();
        files.insert(0, entry);
        let error = crate::service::publish_spool_restore(
            &root,
            &stage,
            &files.iter().collect::<Vec<_>>(),
            |_| fs::write(root.join(".spool"), b"unique collision"),
        )
        .unwrap_err();
        assert!(error.to_string().contains("intent retained"));
        assert!(pending(&root).unwrap());
        let inode = fs::metadata(root.join("QGPL")).unwrap().ino();
        let intent = fs::read_dir(root.join(PENDING))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let mut operation = read_operation(&intent).unwrap();
        assert_eq!(operation.actions.len(), 2);
        assert_eq!(operation.next, 1);
        operation.next = 0;
        crate::persistence::atomic_write(&intent, &serde_json::to_vec(&operation).unwrap(), 0o600)
            .unwrap();
        assert!(recover(&root).is_err());
        assert_eq!(fs::metadata(root.join("QGPL")).unwrap().ino(), inode);
        assert_eq!(fs::read(root.join(".spool")).unwrap(), b"unique collision");
        fs::rename(root.join(".spool"), root.join(".preserved-collision")).unwrap();
        recover(&root).unwrap();
        recover(&root).unwrap();
        assert!(!pending(&root).unwrap());
        assert_eq!(fs::metadata(root.join("QGPL")).unwrap().ino(), inode);
        assert_eq!(fs::read_dir(root.join("QGPL")).unwrap().count(), 2);
        for entry in &files {
            for (name, value) in &entry.attributes {
                assert_eq!(
                    xattr::get(root.join(&entry.path), name).unwrap().as_ref(),
                    Some(value)
                );
            }
        }
        assert_eq!(
            fs::read(root.join(".spool/state.json")).unwrap(),
            b"synthetic pinned component"
        );
    }
    #[test]
    fn unaccepted_spool_library_inventory_keeps_uncaptured_material_without_publication() {
        let (_base, root, stage, mut files) = fixture();
        // The inventory guard runs before canonical carrier validation; this
        // injection must preserve unique data even when no intent was accepted.
        files.insert(
            0,
            crate::component_backup::CatalogEntry {
                path: "NEWLIB".into(),
                directory: true,
                uid: unsafe { libc::geteuid() },
                gid: unsafe { libc::getegid() },
                mode: 0o700,
                content: None,
                attributes: [("user.l400.objtype".into(), b"*LIB".to_vec())].into(),
            },
        );
        for entry in &mut files[1..] {
            entry.path = entry.path.replace("QGPL/", "NEWLIB/");
        }
        let error = crate::service::publish_spool_restore(
            &root,
            &stage,
            &files.iter().collect::<Vec<_>>(),
            |component| {
                fs::write(
                    component.parent().unwrap().join("L0000/UNIQUE"),
                    b"preserve uncaptured library material",
                )
            },
        )
        .unwrap_err();
        assert!(error.to_string().contains("staging preserved"));
        assert!(!pending(&root).unwrap());
        assert!(!root.join("NEWLIB").exists());
        assert!(!root.join(".spool").exists());
        let retained = fs::read_dir(&root)
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| {
                p.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with(".spool-restore-uncommitted-")
            })
            .unwrap();
        recover(&root).unwrap();
        assert_eq!(
            fs::read(retained.join("L0000/UNIQUE")).unwrap(),
            b"preserve uncaptured library material"
        );
    }
    #[test]
    fn interrupted_spool_restore_replays_queue_moves_before_component_without_adopting_collision() {
        for component_collision in [false, true] {
            let (_base, root, stage, files) = fixture();
            let component_inode = fs::metadata(&stage).unwrap().ino();
            let collision = if component_collision {
                root.join(".spool")
            } else {
                root.join("QGPL/TWO")
            };
            let error = crate::service::publish_spool_restore(
                &root,
                &stage,
                &files.iter().collect::<Vec<_>>(),
                |_| fs::write(&collision, b"unique competing material"),
            )
            .unwrap_err();
            assert!(error.to_string().contains("intent retained"));
            assert!(pending(&root).unwrap());
            assert_eq!(fs::read(&collision).unwrap(), b"unique competing material");
            let first_inode = fs::metadata(root.join("QGPL/ONE")).unwrap().ino();
            let intent = fs::read_dir(root.join(PENDING))
                .unwrap()
                .next()
                .unwrap()
                .unwrap()
                .path();
            let mut operation = read_operation(&intent).unwrap();
            assert_eq!(operation.command, "RSTSPOOL");
            assert_eq!(operation.next, if component_collision { 2 } else { 1 });
            // Explicitly simulate a crash before progress persistence. The Move
            // identities must recognize already-published original inodes.
            operation.next = 0;
            crate::persistence::atomic_write(
                &intent,
                &serde_json::to_vec(&operation).unwrap(),
                0o600,
            )
            .unwrap();
            assert!(recover(&root).is_err());
            assert_eq!(
                fs::metadata(root.join("QGPL/ONE")).unwrap().ino(),
                first_inode
            );
            assert_eq!(fs::read(&collision).unwrap(), b"unique competing material");
            let retained = root.join(".preserved-fixture-collision");
            fs::rename(&collision, &retained).unwrap();
            recover(&root).unwrap();
            recover(&root).unwrap();
            assert!(!pending(&root).unwrap());
            assert_eq!(
                fs::metadata(root.join(".spool")).unwrap().ino(),
                component_inode
            );
            assert_eq!(
                fs::metadata(root.join("QGPL/ONE")).unwrap().ino(),
                first_inode
            );
            assert_eq!(
                fs::read(root.join(".spool/state.json")).unwrap(),
                b"synthetic pinned component"
            );
            assert_eq!(fs::read(retained).unwrap(), b"unique competing material");
            for entry in &files {
                let path = root.join(&entry.path);
                assert_eq!(fs::metadata(&path).unwrap().mode() & 0o7777, 0o600);
                for (name, value) in &entry.attributes {
                    assert_eq!(xattr::get(&path, name).unwrap().as_ref(), Some(value));
                }
            }
            assert_eq!(fs::read_dir(root.join(AUDIT)).unwrap().count(), 1);
        }
    }
    #[test]
    fn unaccepted_spool_catalog_staging_preserves_unique_material_outside_orphan_cleanup() {
        for corrupt_carrier in [false, true] {
            let (_base, root, stage, files) = fixture();
            let error = crate::service::publish_spool_restore(
                &root,
                &stage,
                &files.iter().collect::<Vec<_>>(),
                |component| {
                    let parent = component.parent().unwrap();
                    fs::write(parent.join("UNIQUE"), b"inspect this unique material")?;
                    if corrupt_carrier {
                        xattr::set(parent.join("M0000"), "user.l400.text", b"changed carrier")
                    } else {
                        Err(invalid("synthetic precommit failure"))
                    }
                },
            )
            .unwrap_err();
            assert!(error.to_string().contains("staging preserved"));
            assert!(!pending(&root).unwrap());
            assert!(!root.join(".spool").exists());
            assert!(!root.join("QGPL/ONE").exists());
            let retained = fs::read_dir(&root)
                .unwrap()
                .map(|e| e.unwrap().path())
                .find(|p| {
                    p.file_name()
                        .unwrap()
                        .to_string_lossy()
                        .starts_with(".spool-restore-uncommitted-")
                })
                .unwrap();
            assert_eq!(
                fs::read(retained.join("UNIQUE")).unwrap(),
                b"inspect this unique material"
            );
            assert!(retained.join("spool/state.json").exists());
            recover(&root).unwrap();
            assert_eq!(
                fs::read(retained.join("UNIQUE")).unwrap(),
                b"inspect this unique material"
            );
        }
    }
}

#[cfg(test)]
pub(crate) use owned_attributes::{
    Attribute, CatalogIdentity, Decision, Delivery, DispositionBlocker, Inspection, Location,
    Match, Provenance, RecordedIdentity, Relation, Sample, Snapshot, Status,
};

#[cfg(test)]
pub(crate) use owned_attributes::{EffectObservation, WriterValidationObservation};
