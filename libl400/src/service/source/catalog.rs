//! A bounded source project generation for whole-file copy and integrity.
use super::*;
use std::{
    ffi::CString,
    fs::File,
    os::fd::{AsRawFd, FromRawFd},
};

const PROJECT_BYTES: usize = 16 * 1024 * 1024;
type Stamp = (u64, u64, u32, u32, u32, u64, i64, i64, i64, i64, u64);
fn stamp(m: &fs::Metadata) -> Stamp {
    (
        m.dev(),
        m.ino(),
        m.mode(),
        m.uid(),
        m.gid(),
        m.len(),
        m.mtime(),
        m.mtime_nsec(),
        m.ctime(),
        m.ctime_nsec(),
        m.nlink(),
    )
}
fn child(directory: &File, name: &str) -> Result<File> {
    let name = CString::new(name).map_err(invalid)?;
    let fd = unsafe {
        libc::openat(
            directory.as_raw_fd(),
            name.as_ptr(),
            libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC,
        )
    };
    if fd < 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(unsafe { File::from_raw_fd(fd) })
}
fn names(path: &Path) -> Result<Vec<String>> {
    let mut result = Vec::new();
    for entry in fs::read_dir(path)?.take(1001) {
        let name = entry?
            .file_name()
            .into_string()
            .map_err(|_| invalid("Source member name is not UTF8"))?;
        if component(&name)? != name {
            return Err(invalid("Source member name is not canonical"));
        }
        result.push(name);
    }
    if result.len() > 1000 {
        return Err(invalid(
            "Source project exceeds1000members; no partial copy",
        ));
    }
    result.sort();
    Ok(result)
}
fn required(file: &File, key: &str) -> Result<Vec<u8>> {
    file.get_xattr(key)?
        .ok_or_else(|| invalid(format!("SRC metadata missing:{key}")))
}
fn text(file: &File, key: &str) -> Result<String> {
    String::from_utf8(required(file, key)?).map_err(invalid)
}
fn number(file: &File, key: &str) -> Result<u64> {
    text(file, key)?.parse().map_err(invalid)
}
pub(in crate::service) struct Member {
    pub(in crate::service) name: String,
    pub(in crate::service) content: String,
    pub(in crate::service) attributes: BTreeMap<String, Vec<u8>>,
    input: File,
    stamp: Stamp,
}
pub(in crate::service) struct Project {
    pub(in crate::service) members: Vec<Member>,
    pub(in crate::service) text: String,
    pub(in crate::service) description: String,
    path: PathBuf,
    directory: File,
    stamp: Stamp,
}
impl Project {
    pub(in crate::service) fn revalidate(&self) -> Result<()> {
        authorize(&self.path, L400Authority::Use)?;
        if stamp(&self.directory.metadata()?) != self.stamp
            || stamp(&fs::symlink_metadata(&self.path)?) != self.stamp
            || names(&self.path)?
                != self
                    .members
                    .iter()
                    .map(|m| m.name.clone())
                    .collect::<Vec<_>>()
        {
            return Err(invalid("Source project generation changed; no publication"));
        }
        for member in &self.members {
            if stamp(&member.input.metadata()?) != member.stamp
                || stamp(&child(&self.directory, &member.name)?.metadata()?) != member.stamp
            {
                return Err(invalid("Source project member changed; no publication"));
            }
        }
        if stamp(&self.directory.metadata()?) != self.stamp
            || stamp(&fs::symlink_metadata(&self.path)?) != self.stamp
        {
            return Err(invalid("Source project namespace changed; no publication"));
        }
        Ok(())
    }
}
pub(in crate::service) fn snapshot(path: &Path) -> Result<Project> {
    let root = object::resolve_l400_root();
    if !path.starts_with(&root) {
        return Err(invalid("SRC outside current root"));
    }
    for p in path.ancestors().take_while(|p| *p != root) {
        if fs::symlink_metadata(p)?.file_type().is_symlink() {
            return Err(invalid("Symbolic SRC path is unsupported"));
        }
    }
    authorize(path, L400Authority::Use)?;
    let directory = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let before = stamp(&directory.metadata()?);
    if required(&directory, "user.l400.objtype")? != b"*FILE"
        || required(&directory, object::L400_OBJATTR_ATTR)? != b"SRC"
    {
        return Err(invalid("SRC type or attribute differs"));
    }
    let id = text(&directory, object::L400_ID_ATTR)?;
    let valid_id = id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
        || id.strip_prefix("FS:").is_some_and(|v| {
            v.split_once(':')
                .is_some_and(|(dev, ino)| dev.parse::<u64>().is_ok() && ino.parse::<u64>().is_ok())
        });
    let created = number(&directory, object::L400_CREATED_ATTR)?;
    if !valid_id
        || text(&directory, object::L400_OWNER_ATTR)?.is_empty()
        || number(&directory, object::L400_OWNER_UID_ATTR)? > u64::from(u32::MAX)
        || created == 0
        || number(&directory, object::L400_CHANGED_ATTR)? < created
        || number(&directory, crate::storage::L400_DATA_FORMAT_VERSION_ATTR)?
            != u64::from(crate::storage::L400_DATA_FORMAT_VERSION)
    {
        return Err(invalid(
            "Invalid SRC identity,owner,timestamps or data version",
        ));
    }
    // A directory's physical length changes with its members; the catalog size
    // is an observation, not the sum of source bytes.
    number(&directory, object::L400_SIZE_ATTR)?;
    let description = text(&directory, object::L400_TEXT_ATTR)?;
    validate_text(&description)?;
    let grants = crate::auth::get_object_authorities(path).map_err(invalid)?;
    for (key, value) in crate::auth::authority_attributes(path, &grants).map_err(invalid)? {
        if directory.get_xattr(&key)?.as_ref() != Some(&value) {
            return Err(invalid("SRC authority projections differ"));
        }
    }
    let mut members = Vec::new();
    let mut bytes = 0usize;
    let mut hash = sha2::Sha256::new();
    hash.update(b"L400_SRC_PROJECT_1");
    for name in names(path)? {
        let input = child(&directory, &name)?;
        let member_stamp = stamp(&input.metadata()?);
        let data = snapshot_input(&id, &path.join(&name), &input)?;
        if validate_type(&data.source_type)? != data.source_type {
            return Err(invalid("SRC member type is not canonical"));
        }
        validate_text(&data.text)?;
        let mut attributes = BTreeMap::new();
        for key in input.list_xattr()? {
            let key = key
                .into_string()
                .map_err(|_| invalid("NonUTF8 member attribute"))?;
            if !["user.l400.srctype", "user.l400.text", records::ATTRIBUTE].contains(&key.as_str())
            {
                return Err(invalid("Unsupported SRC member metadata; no silent loss"));
            }
            attributes.insert(key.clone(), required(&input, &key)?);
        }
        if attributes.get(records::ATTRIBUTE) != data.encoded_records.as_ref() {
            return Err(invalid("Source records changed during snapshot"));
        }
        bytes = bytes
            .checked_add(data.content.len())
            .and_then(|n| {
                n.checked_add(
                    attributes
                        .iter()
                        .map(|(k, v)| k.len() + v.len())
                        .sum::<usize>(),
                )
            })
            .ok_or_else(|| invalid("SRC byte capacity overflow"))?;
        if bytes > PROJECT_BYTES {
            return Err(invalid(
                "Source project exceeds16MiB content/metadata; no partial copy",
            ));
        }
        hash.update(name.len().to_le_bytes());
        hash.update(name.as_bytes());
        hash.update(data.content.len().to_le_bytes());
        hash.update(data.content.as_bytes());
        hash.update(attributes.len().to_le_bytes());
        for (key, value) in &attributes {
            hash.update(key.len().to_le_bytes());
            hash.update(key.as_bytes());
            hash.update(value.len().to_le_bytes());
            hash.update(value);
        }
        if stamp(&input.metadata()?) != member_stamp {
            return Err(invalid("Source member changed during snapshot"));
        }
        members.push(Member {
            name,
            content: data.content,
            attributes,
            input,
            stamp: member_stamp,
        });
    }
    let digest: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    let result = Project {
        description: format!(
            "Validated SRC:{} members,{bytes} source/metadata bytes,SHA256{digest}",
            members.len()
        ),
        members,
        text: description,
        path: path.into(),
        directory,
        stamp: before,
    };
    result.revalidate()?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn fixture() -> (tempfile::TempDir, crate::context::ExecutionContext) {
        let (root, context) = crate::service::data_area::tests::fixture();
        crate::context::with_context(&context, || {
            crate::bootstrap_l400_root(root.path()).unwrap();
            execute(
                None,
                "CRTSRCPF",
                "FILE(QGPL/PROJECT) TEXT('source project')",
            )
            .unwrap();
        });
        (root, context)
    }
    fn member(source: &Path, name: &str, bytes: &[u8]) {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(source.join(name))
            .unwrap();
        f.write_all(bytes).unwrap();
    }
    #[test]
    fn copy_preserves_complete_supported_project_and_legacy_attribute_absence() {
        let (root, context) = fixture();
        crate::context::with_context(&context, || {
            let source = root.path().join("QGPL/PROJECT");
            let target = root.path().join("QGPL/CLONE");
            member(&source, "APP.C", b"int main(void){return 0;}\n");
            member(&source, "LEGACY", b"legacy\n");
            let path = source.join("APP.C");
            xattr::set(&path, "user.l400.srctype", b"C").unwrap();
            xattr::set(&path, "user.l400.text", b"typed").unwrap();
            let record = records::Records::unknown("int main(void){return 0;}\n")
                .encode("int main(void){return 0;}\n")
                .unwrap();
            xattr::set(&path, records::ATTRIBUTE, &record).unwrap();
            let original = snapshot(&source).unwrap();
            crate::service::filesystem::copy_source_file(root.path(), &source, &target).unwrap();
            let copied = snapshot(&target).unwrap();
            assert_eq!(copied.description, original.description);
            assert_eq!(copied.text, original.text);
            assert_eq!(copied.members.len(), 2);
            assert_ne!(
                crate::service::filesystem::object_id(&source).unwrap(),
                crate::service::filesystem::object_id(&target).unwrap()
            );
            assert_eq!(target.metadata().unwrap().mode() & 0o7777, 0o700);
            assert_eq!(
                xattr::get(&target, crate::auth::L400_AUTH_ATTR)
                    .unwrap()
                    .unwrap(),
                b"*PUBLIC:*EXCLUDE"
            );
            for m in &original.members {
                let p = target.join(&m.name);
                assert_eq!(fs::read(&p).unwrap(), m.content.as_bytes());
                assert_eq!(p.metadata().unwrap().mode() & 0o7777, 0o600);
                assert_eq!(xattr::list(&p).unwrap().count(), m.attributes.len());
                for (k, v) in &m.attributes {
                    assert_eq!(xattr::get(&p, k).unwrap().as_ref(), Some(v));
                }
            }
            assert!(xattr::list(target.join("LEGACY")).unwrap().next().is_none());
            let before = super::super::snapshot(&source, "APP.C").unwrap().revision;
            let next = super::super::snapshot(&target, "APP.C").unwrap().revision;
            assert_ne!(before, next);
            original.revalidate().unwrap();
            let checked =
                crate::service::integrity::execute(None, "OBJ(QGPL/CLONE) OBJTYPE(*FILE)").unwrap();
            assert_eq!(checked.tables[0].rows.len(), 3);
            assert!(!checked.message.contains("int main"));
        });
    }
    #[test]
    fn changed_members_or_namespace_invalidate_the_captured_generation() {
        for change in ["content", "metadata", "member-added", "member-replaced"] {
            let (root, context) = fixture();
            crate::context::with_context(&context, || {
                let source = root.path().join("QGPL/PROJECT");
                member(&source, "APP", b"old");
                let before = snapshot(&source).unwrap();
                match change {
                    "content" => fs::write(source.join("APP"), b"new").unwrap(),
                    "metadata" => {
                        xattr::set(source.join("APP"), "user.l400.text", b"changed").unwrap()
                    }
                    "member-added" => member(&source, "ADDED", b"new"),
                    _ => {
                        fs::remove_file(source.join("APP")).unwrap();
                        member(&source, "APP", b"old");
                    }
                }
                assert!(before.revalidate().is_err(), "{change}");
            });
        }
    }
    #[test]
    fn unsafe_or_unsupported_members_refuse_the_entire_project() {
        for kind in [
            "symlink",
            "hardlink",
            "fifo",
            "directory",
            "oversized",
            "nul",
            "unknown-attribute",
            "bad-records",
            "bad-type",
        ] {
            let (root, context) = fixture();
            crate::context::with_context(&context, || {
                let source = root.path().join("QGPL/PROJECT");
                member(&source, "GOOD", b"valid");
                let bad = source.join("BAD");
                match kind {
                    "symlink" => std::os::unix::fs::symlink("GOOD", &bad).unwrap(),
                    "hardlink" => fs::hard_link(source.join("GOOD"), &bad).unwrap(),
                    "fifo" => {
                        let p = CString::new(bad.as_os_str().as_encoded_bytes()).unwrap();
                        assert_eq!(unsafe { libc::mkfifo(p.as_ptr(), 0o600) }, 0);
                    }
                    "directory" => fs::create_dir(&bad).unwrap(),
                    "oversized" => member(&source, "BAD", &vec![b'x'; 65537]),
                    "nul" => member(&source, "BAD", b"bad\0source"),
                    _ => {
                        member(&source, "BAD", b"valid");
                        let (key, value): (&str, &[u8]) = match kind {
                            "unknown-attribute" => ("user.other", b"unsupported".as_slice()),
                            "bad-records" => (records::ATTRIBUTE, b"bad"),
                            _ => ("user.l400.srctype", b"bad type"),
                        };
                        xattr::set(&bad, key, value).unwrap();
                    }
                }
                assert!(
                    crate::service::filesystem::copy_source_file(
                        root.path(),
                        &source,
                        &root.path().join("QGPL/CLONE")
                    )
                    .is_err(),
                    "{kind}"
                );
                assert!(!root.path().join("QGPL/CLONE").exists());
                assert_eq!(fs::read(source.join("GOOD")).unwrap(), b"valid");
            });
        }
    }
    #[test]
    fn empty_exact_member_and_project_capacity_boundaries_are_not_truncated() {
        let (root, context) = fixture();
        crate::context::with_context(&context, || {
            let source = root.path().join("QGPL/PROJECT");
            assert!(snapshot(&source).unwrap().members.is_empty());
            crate::service::filesystem::copy_source_file(
                root.path(),
                &source,
                &root.path().join("QGPL/EMPTY"),
            )
            .unwrap();
            for i in 0..256 {
                member(&source, &format!("M{i:04}"), &vec![b'x'; 65536]);
            }
            assert_eq!(snapshot(&source).unwrap().members.len(), 256);
            crate::service::filesystem::copy_source_file(
                root.path(),
                &source,
                &root.path().join("QGPL/EXACT"),
            )
            .unwrap();
            member(&source, "PLUS", b"x");
            assert!(snapshot(&source).is_err());
            assert!(
                crate::service::filesystem::copy_source_file(
                    root.path(),
                    &source,
                    &root.path().join("QGPL/OVER")
                )
                .is_err()
            );
            assert!(!root.path().join("QGPL/OVER").exists());
            assert_eq!(
                fs::read(root.path().join("QGPL/EXACT/M0255"))
                    .unwrap()
                    .len(),
                65536
            );
        });
        let (root, context) = fixture();
        crate::context::with_context(&context, || {
            let source = root.path().join("QGPL/PROJECT");
            for i in 0..1000 {
                member(&source, &format!("M{i:04}"), b"");
            }
            assert_eq!(snapshot(&source).unwrap().members.len(), 1000);
            member(&source, "OVER", b"");
            assert!(snapshot(&source).is_err());
        });
    }
}
