//! Read-only integrity of the canonical unsigned D13A subset. Never extract or authorize.
use crate::{metadata as package, options::Options};
use sha2::{Digest, Sha256};
use std::{
    fs::OpenOptions,
    io::{self, BufReader, Read, Seek, SeekFrom},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};

const MAX_MANIFEST: u64 = 1024 * 1024;
const MAX_CHECKSUM: u64 = 64 * 1024;

fn invalid(message: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_string())
}
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn quoted(value: &str) -> io::Result<String> {
    let raw = value
        .strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .ok_or_else(|| invalid("Canonical quoted metadata required"))?;
    let mut chars = raw.chars();
    let mut result = String::new();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some(c @ ('"' | '\\')) => result.push(c),
                _ => return Err(invalid("Unsupported staging metadata escape")),
            },
            '"' => return Err(invalid("Unescaped quote in metadata")),
            c if c.is_control() => return Err(invalid("Control character in metadata")),
            c => result.push(c),
        }
    }
    Ok(result)
}
fn parse_manifest(bytes: &[u8]) -> io::Result<Options> {
    let text = std::str::from_utf8(bytes).map_err(invalid)?;
    let mut lines = text.lines();
    if lines.next() != Some("[package]") {
        return Err(invalid("Canonical package section required"));
    }
    let mut args = Vec::new();
    for (key, flag) in [
        ("id", "--id"),
        ("name", "--name"),
        ("version", "--target-version"),
        ("origin_version", "--origin-version"),
        ("release_date", "--release-date"),
    ] {
        let line = lines
            .next()
            .ok_or_else(|| invalid("Missing package field"))?;
        let raw = line
            .strip_prefix(&format!("{key} = "))
            .ok_or_else(|| invalid("Missing, duplicate or unordered package field"))?;
        let value = quoted(raw)?;
        if !value.is_empty() || !["origin_version", "release_date"].contains(&key) {
            args.extend([flag.to_string(), value]);
        }
    }
    if lines.next()
        != Some(
            "description = \"Unsigned staging archive; requires independent trusted signature and reviewed application\"",
        )
        || lines.next() != Some("")
        || lines.next() != Some("[files]")
    {
        return Err(invalid("Unsupported package description or files section"));
    }
    args.push("--files".into());
    for (at, line) in lines.enumerate() {
        if at >= crate::options::MAX_FILES {
            return Err(invalid("At most128 staging files allowed"));
        }
        let (name, destination) = line
            .split_once(" = ")
            .ok_or_else(|| invalid("Canonical file mapping required"))?;
        // Prefix the synthetic source so a valid basename beginning '--' cannot
        // be interpreted as a CLI flag by the shared creation validator.
        args.push(format!("./{}:{}", quoted(name)?, quoted(destination)?));
    }
    args.extend(["--output".into(), "/unused/staging.tar.gz".into()]);
    let options = Options::parse(&args).map_err(invalid)?;
    // Restrict this reader to the exact published creator subset, not general TOML.
    if package::manifest(&options).as_bytes() != bytes {
        return Err(invalid(
            "Noncanonical, unordered or ambiguous staging manifest",
        ));
    }
    Ok(options)
}
fn expected_header(name: &str, mode: u32, size: u64, kind: tar::EntryType) -> tar::Header {
    let mut header = tar::Header::new_gnu();
    let raw = name.as_bytes();
    let name_field = &mut header.as_gnu_mut().unwrap().name;
    let count = raw.len().min(name_field.len());
    name_field[..count].copy_from_slice(&raw[..count]);
    header.set_mode(mode);
    header.set_size(size);
    header.set_uid(0);
    header.set_gid(0);
    header.set_mtime(0);
    header.set_entry_type(kind);
    header.set_cksum();
    header
}
fn header(
    reader: &mut impl Read,
    name: &str,
    maximum: u64,
    fixed_mode: Option<u32>,
) -> io::Result<(u64, u32)> {
    if name.len() > 100 {
        let mut bytes = [0; 512];
        reader.read_exact(&mut bytes)?;
        let expected = expected_header(
            "././@LongLink",
            0o644,
            name.len() as u64 + 1,
            tar::EntryType::GNULongName,
        );
        if &bytes != expected.as_bytes() {
            return Err(invalid("Invalid or misplaced GNU staging longname"));
        }
        let mut longname = vec![0; name.len() + 1];
        reader.read_exact(&mut longname)?;
        if longname[..name.len()] != *name.as_bytes() || longname[name.len()] != 0 {
            return Err(invalid("GNU staging longname does not match manifest"));
        }
        padding(reader, longname.len() as u64)?;
    }
    let mut bytes = [0; 512];
    reader.read_exact(&mut bytes)?;
    let header = tar::Header::from_byte_slice(&bytes);
    let size = header.size()?;
    let mode = header.mode()?;
    if size > maximum || mode > 0o777 || fixed_mode.is_some_and(|fixed| mode != fixed) {
        return Err(invalid("Staging member size or mode outside contract"));
    }
    let expected = expected_header(name, mode, size, tar::EntryType::Regular);
    if &bytes != expected.as_bytes() {
        return Err(invalid(
            "Unexpected staging header, order, path, metadata or member type",
        ));
    }
    Ok((size, mode))
}
fn padding(reader: &mut impl Read, size: u64) -> io::Result<()> {
    let count = (512 - size % 512) % 512;
    let mut bytes = [0; 512];
    reader.read_exact(&mut bytes[..count as usize])?;
    if bytes[..count as usize].iter().any(|b| *b != 0) {
        return Err(invalid("Nonzero staging padding"));
    }
    Ok(())
}
fn metadata(reader: &mut impl Read, name: &str, maximum: u64) -> io::Result<Vec<u8>> {
    let (size, _) = header(reader, name, maximum, Some(0o644))?;
    let mut bytes = vec![0; size as usize];
    reader.read_exact(&mut bytes)?;
    padding(reader, size)?;
    Ok(bytes)
}
struct Hashed<R> {
    inner: R,
    hash: Sha256,
    bytes: u64,
}
impl<R: Read> Read for Hashed<R> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        if bytes.is_empty() {
            return Ok(0);
        }
        let remaining = (package::MAX_ARCHIVE + 1).saturating_sub(self.bytes);
        if remaining == 0 {
            return Err(invalid("Compressed staging exceeds size limit"));
        }
        let maximum = bytes.len().min(remaining as usize);
        let count = self.inner.read(&mut bytes[..maximum])?;
        self.hash.update(&bytes[..count]);
        self.bytes += count as u64;
        Ok(count)
    }
}
/// Observed canonical staging content. Not a signature, destination permission
/// or promise that these modes are authorized to install.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Payload {
    pub name: String,
    pub destination: String,
    pub mode: u32,
    pub bytes: u64,
    pub sha256: String,
}
#[derive(Clone, Debug)]
pub struct Verified {
    pub id: String,
    pub version: String,
    pub name: String,
    pub origin_version: String,
    pub release_date: String,
    pub files: usize,
    pub payload_bytes: u64,
    pub archive_sha256: String,
    pub payloads: Vec<Payload>,
}
fn stream(reader: &mut impl Read) -> io::Result<(Options, u64, Vec<Payload>)> {
    let manifest = metadata(reader, "manifest.toml", MAX_MANIFEST)?;
    let options = parse_manifest(&manifest)?;
    let checksums = metadata(reader, "checksum.sha256", MAX_CHECKSUM)?;
    let mut expected = format!("{}  manifest.toml\n", hex(&Sha256::digest(&manifest)));
    let mut total = 0u64;
    let mut payloads = Vec::with_capacity(options.files.len());
    for input in &options.files {
        let name = format!("files/{}", input.name);
        let (size, mode) = header(reader, &name, package::MAX_FILE, None)?;
        total = total
            .checked_add(size)
            .ok_or_else(|| invalid("Staging size overflow"))?;
        if total > package::MAX_TOTAL {
            return Err(invalid("Staging payload exceeds512MiB"));
        }
        let mut hash = Sha256::new();
        let mut remaining = size;
        let mut buffer = [0; 65536];
        while remaining != 0 {
            let count = remaining.min(buffer.len() as u64) as usize;
            reader.read_exact(&mut buffer[..count])?;
            hash.update(&buffer[..count]);
            remaining -= count as u64;
        }
        padding(reader, size)?;
        let sha256 = hex(&hash.finalize());
        expected.push_str(&format!("{sha256}  {name}\n"));
        payloads.push(Payload {
            name: input.name.clone(),
            destination: input.destination.clone(),
            mode,
            bytes: size,
            sha256,
        });
    }
    if checksums != expected.as_bytes() {
        return Err(invalid(
            "Staging checksum inventory or payload integrity mismatch",
        ));
    }
    let mut end = [0; 1024];
    reader.read_exact(&mut end)?;
    if end.iter().any(|b| *b != 0) || reader.read(&mut [0; 1])? != 0 {
        return Err(invalid("Unexpected trailing staging member or bytes"));
    }
    Ok((options, total, payloads))
}
pub fn verify(path: &Path) -> io::Result<Verified> {
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let before = file.metadata()?;
    if !before.is_file() || before.nlink() != 1 || before.len() > package::MAX_ARCHIVE {
        return Err(invalid(
            "Staging input requires a regular single-link bounded archive",
        ));
    }
    // D13A emits a fixed minimal gzip header. Reject optional unbounded names/comments
    // before flate2 can allocate them from an untrusted local input.
    let mut gzip_header = [0; 10];
    file.read_exact(&mut gzip_header)?;
    if gzip_header != [0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 255] {
        return Err(invalid("Canonical D13A minimal gzip header required"));
    }
    file.seek(SeekFrom::Start(0))?;
    let source = Hashed {
        inner: file,
        hash: Sha256::new(),
        bytes: 0,
    };
    let gzip = flate2::bufread::GzDecoder::new(BufReader::new(source));
    let mut bounded = gzip.take(package::MAX_TOTAL + MAX_MANIFEST + 1024 * 1024);
    let (options, payload_bytes, payloads) = stream(&mut bounded)?;
    if bounded.limit() == 0 {
        return Err(invalid("Uncompressed staging exceeds size limit"));
    }
    // Reading through gzip EOF above validates its CRC. Reject extra compressed members too.
    let mut compressed = bounded.into_inner().into_inner();
    if compressed.read(&mut [0; 1])? != 0 {
        return Err(invalid("Trailing or concatenated gzip input"));
    }
    let source = compressed.into_inner();
    let after = source.inner.metadata()?;
    if source.bytes != before.len()
        || source.bytes > package::MAX_ARCHIVE
        || package::stable(&before) != package::stable(&after)
        || after.nlink() != 1
        || before.mode() != after.mode()
        || before.uid() != after.uid()
        || before.gid() != after.gid()
    {
        return Err(invalid("Staging input changed during verification"));
    }
    Ok(Verified {
        id: options.id,
        version: options.target,
        name: options.name,
        origin_version: options.origin,
        release_date: options.release_date,
        files: options.files.len(),
        payload_bytes,
        archive_sha256: hex(&source.hash.finalize()),
        payloads,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn options() -> Options {
        Options::parse(&[
            "--id".into(),
            "PTF1".into(),
            "--name".into(),
            "Fix \"read\" \\ José".into(),
            "--target-version".into(),
            "0.2.1".into(),
            "--files".into(),
            "alpha:/l400/QGPL/EXACT:640".into(),
            "--output".into(),
            "/unused/archive".into(),
        ])
        .unwrap()
    }
    #[test]
    fn manifest_requires_exact_typed_inventory_without_general_toml_ambiguity() {
        let canonical = package::manifest(&options());
        let parsed = parse_manifest(canonical.as_bytes()).unwrap();
        assert_eq!(parsed.name, "Fix \"read\" \\ José");
        assert_eq!(parsed.files[0].destination, "/l400/QGPL/EXACT");
        for bad in [
            canonical.replace("id = \"PTF1\"", "id = \"PTF1\"\nid = \"PTF2\""),
            canonical.replace("/l400/QGPL/EXACT", "/l400/../EXACT"),
            canonical.replace("\"alpha\"", "\"../alpha\""),
            canonical.replace("release_date = \"\"", "release_date = \"2026-02-29\""),
            canonical.replace("[files]", "[files]\n\"alpha\" = \"/duplicate\""),
            canonical.replace("name = ", "name = \"bad\\u0000\" # "),
            format!("{canonical}# trailing unknown metadata\n"),
            canonical.trim_end().to_string(),
        ] {
            assert!(parse_manifest(bad.as_bytes()).is_err(), "{bad}");
        }
    }
    #[test]
    fn dangerous_header_size_type_and_metadata_fail_before_reading_payload() {
        for (mode, size, kind) in [
            (0o644, package::MAX_FILE + 1, tar::EntryType::Regular),
            (0o4755, 1, tar::EntryType::Regular),
            (0o644, 1, tar::EntryType::Symlink),
            (0o644, 1, tar::EntryType::GNUSparse),
        ] {
            let raw = expected_header("files/alpha", mode, size, kind);
            assert!(
                header(
                    &mut raw.as_bytes().as_slice(),
                    "files/alpha",
                    package::MAX_FILE,
                    None
                )
                .is_err()
            );
        }
        let mut raw = expected_header("files/alpha", 0o644, 1, tar::EntryType::Regular);
        raw.set_uid(1);
        raw.set_cksum();
        assert!(
            header(
                &mut raw.as_bytes().as_slice(),
                "files/alpha",
                package::MAX_FILE,
                None
            )
            .is_err()
        );
        let valid = expected_header("files/alpha", 0, 0, tar::EntryType::Regular);
        assert_eq!(
            header(
                &mut valid.as_bytes().as_slice(),
                "files/alpha",
                package::MAX_FILE,
                None
            )
            .unwrap(),
            (0, 0)
        );
    }
    #[test]
    fn longname_extension_is_bound_to_the_immediate_expected_safe_member() {
        let name = format!("files/{}", "a".repeat(128));
        let extension = expected_header(
            "././@LongLink",
            0o644,
            name.len() as u64 + 1,
            tar::EntryType::GNULongName,
        );
        let mut bytes = extension.as_bytes().to_vec();
        bytes.extend(name.as_bytes());
        bytes.push(0);
        bytes.resize(1024, 0);
        bytes.extend(expected_header(&name, 0o600, 0, tar::EntryType::Regular).as_bytes());
        assert_eq!(
            header(&mut bytes.as_slice(), &name, 1, None).unwrap(),
            (0, 0o600)
        );
        bytes[512] = b'/';
        assert!(header(&mut bytes.as_slice(), &name, 1, None).is_err());
        bytes[512] = b'f';
        bytes[1024] = b'/';
        assert!(header(&mut bytes.as_slice(), &name, 1, None).is_err());
    }
}
