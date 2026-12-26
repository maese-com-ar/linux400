//! Read-only pinned compiler input. Uses the SAME source authority/read helpers;
//! no compiler, object publication, job dispatch, journal or history operation.
use super::*;
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Pinned {
    pub source: CompilationMember,
    pub revision: String,
    pub ownership_sha256: String,
}
type Stamp = (u64, u64, u32, u32, u32, u64, u64, i64, i64, i64, i64);
fn stamp(m: &fs::Metadata) -> Stamp {
    (
        m.dev(),
        m.ino(),
        m.mode(),
        m.uid(),
        m.gid(),
        m.len(),
        m.nlink(),
        m.mtime(),
        m.mtime_nsec(),
        m.ctime(),
        m.ctime_nsec(),
    )
}
fn attr(file: &fs::File, key: &str) -> Result<Vec<u8>> {
    file.get_xattr(key)?
        .filter(|b| !b.is_empty())
        .ok_or_else(|| invalid("Compiler source identity/ownership metadata missing"))
}
fn owner(file: &fs::File) -> Result<(Vec<u8>, Vec<u8>, Vec<u8>)> {
    Ok((
        attr(file, object::L400_ID_ATTR)?,
        attr(file, object::L400_OWNER_ATTR)?,
        attr(file, object::L400_OWNER_UID_ATTR)?,
    ))
}
pub(crate) fn read(spec: &str, member: &str) -> Result<Pinned> {
    if crate::cancellation::requested() {
        return Err(invalid("Compilation snapshot cancelled"));
    }
    let path = target(spec, false)?;
    authorize(&path, L400Authority::Use)?;
    let directory = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&path)?;
    let dir = directory.metadata()?;
    let ownership = owner(&directory)?;
    let file_id = String::from_utf8(ownership.0.clone()).map_err(invalid)?;
    if file_id.len() > 128 || !file_id.bytes().all(|b| b.is_ascii_graphic() && b != b'=') {
        return Err(invalid("Invalid compiler source object identity"));
    }
    let name = component(member)?;
    let member_path = path.join(&name);
    let input = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&member_path)?;
    let before = stamp(&input.metadata()?);
    let snap = snapshot_input(&file_id, &member_path, &input)?;
    let current = fs::symlink_metadata(&path)?;
    if stamp(&dir) != stamp(&directory.metadata()?)
        || stamp(&dir) != stamp(&current)
        || before != stamp(&input.metadata()?)
        || before != stamp(&fs::symlink_metadata(&member_path)?)
        || owner(&directory)? != ownership
        || (dir.dev(), dir.ino()) != (current.dev(), current.ino())
        || current.file_type().is_symlink()
    {
        return Err(invalid("Compiler source changed while being read"));
    }
    // Recheck live authority after reading; no cached boolean becomes permission.
    authorize(&path, L400Authority::Use)?;
    if crate::cancellation::requested() {
        return Err(invalid("Compilation snapshot cancelled after read"));
    }
    let mut owner_hash = sha2::Sha256::new();
    owner_hash.update(dir.dev().to_le_bytes());
    owner_hash.update(dir.ino().to_le_bytes());
    owner_hash.update(dir.mode().to_le_bytes());
    owner_hash.update(dir.uid().to_le_bytes());
    owner_hash.update(dir.gid().to_le_bytes());
    for bytes in [&ownership.0, &ownership.1, &ownership.2] {
        owner_hash.update((bytes.len() as u64).to_le_bytes());
        owner_hash.update(bytes);
    }
    let ownership_sha256 = owner_hash
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let mut hash = sha2::Sha256::new();
    hash.update(snap.revision.as_bytes());
    hash.update(format!("{before:?}").as_bytes());
    hash.update(ownership_sha256.as_bytes());
    Ok(Pinned {
        source: CompilationMember {
            name: name.clone(),
            reference: format!(
                "{}/{}({name})",
                path.parent()
                    .unwrap()
                    .file_name()
                    .unwrap()
                    .to_string_lossy(),
                path.file_name().unwrap().to_string_lossy()
            ),
            file_id,
            content: snap.content,
        },
        revision: hash.finalize().iter().map(|b| format!("{b:02x}")).collect(),
        ownership_sha256,
    })
}
