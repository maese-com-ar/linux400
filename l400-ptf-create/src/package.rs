//! Unsigned staging only: no trust decision, installation, script or host apply.
use crate::options::{Input, Options};
use sha2::{Digest, Sha256};
use std::{
    fs::{File, Metadata, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    os::{
        fd::AsRawFd,
        unix::fs::{MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
};

pub(crate) const MAX_FILE: u64 = 256 * 1024 * 1024;
pub(crate) const MAX_TOTAL: u64 = 512 * 1024 * 1024;
pub(crate) const MAX_ARCHIVE: u64 = MAX_TOTAL + 1024 * 1024;
fn invalid(message: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_string())
}
fn digest(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn quoted(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}
pub(crate) fn stable(metadata: &Metadata) -> (u64, u64, u64, i64, i64, i64, i64) {
    (
        metadata.dev(),
        metadata.ino(),
        metadata.len(),
        metadata.mtime(),
        metadata.mtime_nsec(),
        metadata.ctime(),
        metadata.ctime_nsec(),
    )
}
fn open_source(input: &Input) -> io::Result<(File, Metadata)> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&input.source)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.nlink() != 1 || metadata.len() > MAX_FILE {
        return Err(invalid(
            "Source requires a regular single-link file of at most256MiB",
        ));
    }
    Ok((file, metadata))
}
struct Snapshot<'a> {
    input: &'a Input,
    file: File,
    size: u64,
    sha256: String,
}
fn snapshot<'a>(
    input: &'a Input,
    mut source: File,
    metadata: Metadata,
    stage: &Path,
) -> io::Result<Snapshot<'a>> {
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(stage.join(&input.name))?;
    let mut hash = Sha256::new();
    let mut size = 0u64;
    let mut buffer = [0u8; 65536];
    let mut bounded = Read::by_ref(&mut source).take(MAX_FILE + 1);
    loop {
        let count = bounded.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        size = size
            .checked_add(count as u64)
            .ok_or_else(|| invalid("Source length overflow"))?;
        if size > MAX_FILE {
            return Err(invalid("Source exceeds256MiB"));
        }
        file.write_all(&buffer[..count])?;
        hash.update(&buffer[..count]);
    }
    let after = source.metadata()?;
    if size != metadata.len()
        || after.nlink() != 1
        || after.mode() != metadata.mode()
        || after.uid() != metadata.uid()
        || after.gid() != metadata.gid()
        || stable(&after) != stable(&metadata)
    {
        return Err(invalid(
            "Source changed while snapshotting; review inputs again",
        ));
    }
    file.sync_all()?;
    file.seek(SeekFrom::Start(0))?;
    Ok(Snapshot {
        input,
        file,
        size,
        sha256: hex(&hash.finalize()),
    })
}
struct Limited<W> {
    inner: W,
    written: u64,
    maximum: u64,
}
impl<W: Write> Write for Limited<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() as u64 > self.maximum - self.written {
            return Err(invalid("Archive size limit reached"));
        }
        let count = self.inner.write(bytes)?;
        self.written += count as u64;
        Ok(count)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}
fn append<W: Write>(
    archive: &mut tar::Builder<W>,
    name: &str,
    mode: u32,
    size: u64,
    source: impl Read,
) -> io::Result<()> {
    let mut header = tar::Header::new_gnu();
    header.set_size(size);
    header.set_mode(mode);
    header.set_uid(0);
    header.set_gid(0);
    header.set_mtime(0);
    header.set_entry_type(tar::EntryType::Regular);
    header.set_cksum();
    archive.append_data(&mut header, name, source)
}
fn parent(output: &Path) -> io::Result<(File, PathBuf)> {
    let path = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let directory = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let metadata = directory.metadata()?;
    if !metadata.is_dir()
        || metadata.uid() != unsafe { libc::geteuid() }
        || metadata.mode() & 0o077 != 0
    {
        return Err(invalid(
            "Output parent must be an existing private current-UID directory",
        ));
    }
    let anchor = PathBuf::from(format!("/proc/self/fd/{}", directory.as_raw_fd()));
    let destination = anchor.join(
        output
            .file_name()
            .ok_or_else(|| invalid("Output filename required"))?,
    );
    match std::fs::symlink_metadata(&destination) {
        Ok(_) => {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Output already exists; never overwritten",
            ))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    Ok((directory, destination))
}
pub(crate) fn manifest(options: &Options) -> String {
    let mut manifest=format!("[package]\nid = {}\nname = {}\nversion = {}\norigin_version = {}\nrelease_date = {}\ndescription = \"Unsigned staging archive; requires independent trusted signature and reviewed application\"\n\n[files]\n",quoted(&options.id),quoted(&options.name),quoted(&options.target),quoted(&options.origin),quoted(&options.release_date));
    for input in &options.files {
        manifest.push_str(&format!(
            "{} = {}\n",
            quoted(&input.name),
            quoted(&input.destination)
        ));
    }
    manifest
}
pub(crate) fn build(options: &Options) -> io::Result<()> {
    let (directory, destination) = parent(&options.output)?;
    let mut inputs = vec![];
    let mut total = 0u64;
    for input in &options.files {
        let (file, metadata) = open_source(input)?;
        total = total
            .checked_add(metadata.len())
            .ok_or_else(|| invalid("Package length overflow"))?;
        if total > MAX_TOTAL {
            return Err(invalid("Package payload exceeds512MiB"));
        }
        inputs.push((input, file, metadata));
    }
    let stage = tempfile::Builder::new()
        .prefix("l400-ptf-staging-")
        .tempdir()?;
    let mut payloads = vec![];
    for (input, file, metadata) in inputs {
        payloads.push(snapshot(input, file, metadata, stage.path())?);
    }
    let manifest = manifest(options);
    if manifest.len() > 1024 * 1024 {
        return Err(invalid("Manifest capacity reached"));
    }
    let mut checksums = format!("{}  manifest.toml\n", digest(manifest.as_bytes()));
    for payload in &payloads {
        checksums.push_str(&format!(
            "{}  files/{}\n",
            payload.sha256, payload.input.name
        ));
    }
    let anchor = destination
        .parent()
        .ok_or_else(|| invalid("Output anchor missing"))?;
    let mut output = tempfile::Builder::new()
        .prefix(".l400-ptf-output-")
        .tempfile_in(anchor)?;
    {
        let limited = Limited {
            inner: output.as_file_mut(),
            written: 0,
            maximum: MAX_ARCHIVE,
        };
        let gzip = flate2::GzBuilder::new()
            .mtime(0)
            .write(limited, flate2::Compression::default());
        let mut archive = tar::Builder::new(gzip);
        append(
            &mut archive,
            "manifest.toml",
            0o644,
            manifest.len() as u64,
            manifest.as_bytes(),
        )?;
        append(
            &mut archive,
            "checksum.sha256",
            0o644,
            checksums.len() as u64,
            checksums.as_bytes(),
        )?;
        for payload in &mut payloads {
            append(
                &mut archive,
                &format!("files/{}", payload.input.name),
                payload.input.mode,
                payload.size,
                &mut payload.file,
            )?;
        }
        archive.finish()?;
        let gzip = archive.into_inner()?;
        gzip.finish()?;
    }
    output.as_file().sync_all()?;
    // No-clobber is also checked atomically at publication, including races.
    let published = output
        .persist_noclobber(&destination)
        .map_err(|e| e.error)?;
    // Keep a possibly published package on sync failure; never remove/retry it.
    directory.sync_all().map_err(|e|io::Error::new(e.kind(),format!("Package may already be published; directory sync failed, inspect output before retry: {e}")))?;
    drop(published);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};
    fn options(root: &Path) -> Options {
        let source = root.join("input");
        std::fs::write(&source, b"synthetic\0payload").unwrap();
        Options::parse(&[
            "--id".into(),
            "PTF1".into(),
            "--name".into(),
            "Fix \"read\" \\ José".into(),
            "--target-version".into(),
            "0.2.1".into(),
            "--files".into(),
            format!("{}:/l400/QGPL/ACTUAL:640", source.display()),
            "--output".into(),
            root.join("package.tar.gz").display().to_string(),
        ])
        .unwrap()
    }
    #[test]
    fn exact_archive_mapping_content_modes_checksums_and_reproducibility_are_preserved() {
        let root = tempfile::tempdir().unwrap();
        let mut options = options(root.path());
        build(&options).unwrap();
        let first = std::fs::read(&options.output).unwrap();
        let gzip = flate2::read::GzDecoder::new(first.as_slice());
        let mut archive = tar::Archive::new(gzip);
        let mut entries = std::collections::BTreeMap::new();
        for entry in archive.entries().unwrap() {
            let mut entry = entry.unwrap();
            let name = entry.path().unwrap().to_string_lossy().to_string();
            let mode = entry.header().mode().unwrap();
            let mut bytes = vec![];
            entry.read_to_end(&mut bytes).unwrap();
            entries.insert(name, (mode, bytes));
        }
        let manifest = String::from_utf8(entries["manifest.toml"].1.clone()).unwrap();
        assert!(manifest.contains("\"input\" = \"/l400/QGPL/ACTUAL\""));
        assert!(manifest.contains("release_date = \"\""));
        assert!(manifest.contains("Fix \\\"read\\\" \\\\ José"));
        assert_eq!(
            entries["files/input"],
            (0o640, b"synthetic\0payload".to_vec())
        );
        let checksum = String::from_utf8(entries["checksum.sha256"].1.clone()).unwrap();
        assert!(checksum.contains(&format!("{}  manifest.toml\n", digest(manifest.as_bytes()))));
        assert!(checksum.contains(&format!("{}  files/input\n", digest(b"synthetic\0payload"))));
        options.output = root.path().join("second.tar.gz");
        build(&options).unwrap();
        assert_eq!(first, std::fs::read(&options.output).unwrap());
    }
    #[test]
    fn missing_unsafe_sources_and_existing_outputs_never_publish_or_clobber() {
        let root = tempfile::tempdir().unwrap();
        let mut options = options(root.path());
        let original = b"previous-package";
        std::fs::write(&options.output, original).unwrap();
        assert!(build(&options).is_err());
        assert_eq!(std::fs::read(&options.output).unwrap(), original);
        std::fs::remove_file(&options.output).unwrap();
        let source = options.files[0].source.clone();
        std::fs::remove_file(&source).unwrap();
        symlink("/missing", &source).unwrap();
        assert!(build(&options).is_err());
        assert!(!options.output.exists());
        std::fs::remove_file(&source).unwrap();
        std::fs::write(&source, b"data").unwrap();
        std::fs::hard_link(&source, root.path().join("alias")).unwrap();
        assert!(build(&options).is_err());
        std::fs::remove_file(root.path().join("alias")).unwrap();
        let file = OpenOptions::new().write(true).open(&source).unwrap();
        file.set_len(MAX_FILE + 1).unwrap();
        assert!(build(&options).is_err());
        assert!(!options.output.exists());
        file.set_len(4).unwrap();
        options.output = root.path().join("shared/package.tar.gz");
        std::fs::create_dir(root.path().join("shared")).unwrap();
        std::fs::set_permissions(
            root.path().join("shared"),
            std::fs::Permissions::from_mode(0o755),
        )
        .unwrap();
        assert!(build(&options).is_err());
    }
    #[test]
    fn writer_bound_and_input_stability_fail_before_unsafe_publication() {
        let mut writer = Limited {
            inner: vec![],
            written: 0,
            maximum: 3,
        };
        writer.write_all(b"ab").unwrap();
        assert!(writer.write_all(b"cd").is_err());
        assert_eq!(writer.inner, b"ab");
        let root = tempfile::tempdir().unwrap();
        let options = options(root.path());
        let (file, metadata) = open_source(&options.files[0]).unwrap();
        std::fs::write(&options.files[0].source, b"changed").unwrap();
        let stage = tempfile::tempdir().unwrap();
        assert!(snapshot(&options.files[0], file, metadata, stage.path()).is_err());
        assert!(!options.output.exists());
        let (file, metadata) = open_source(&options.files[0]).unwrap();
        std::fs::hard_link(&options.files[0].source, root.path().join("late-alias")).unwrap();
        let stage = tempfile::tempdir().unwrap();
        assert!(snapshot(&options.files[0], file, metadata, stage.path()).is_err());
        assert!(!options.output.exists());
    }
    #[test]
    fn output_parent_descriptor_stays_anchored_when_its_path_is_replaced() {
        let root = tempfile::tempdir().unwrap();
        let original = root.path().join("original");
        let moved = root.path().join("moved");
        std::fs::create_dir(&original).unwrap();
        std::fs::set_permissions(&original, std::fs::Permissions::from_mode(0o700)).unwrap();
        let (directory, destination) = parent(&original.join("package.tar.gz")).unwrap();
        std::fs::rename(&original, &moved).unwrap();
        std::fs::create_dir(&original).unwrap();
        let mut output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(destination)
            .unwrap();
        output.write_all(b"anchored").unwrap();
        output.sync_all().unwrap();
        directory.sync_all().unwrap();
        assert_eq!(
            std::fs::read(moved.join("package.tar.gz")).unwrap(),
            b"anchored"
        );
        assert!(!original.join("package.tar.gz").exists());
    }
}
