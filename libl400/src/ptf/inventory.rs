//! Bounded read-only cache inspection. No extraction, scripts or installed state.
use super::PtfPackage;
pub use l400_ptf_create::verify::Payload;
use std::{
    fs::{self, OpenOptions},
    io,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};
pub const MAX_ENTRIES: usize = 128;
const MAX_BYTES: u64 = 2 * l400_ptf_create::metadata::MAX_ARCHIVE;
#[derive(Clone, Debug)]
pub struct Archive {
    pub source: PathBuf,
    pub package: PtfPackage,
    pub archive_sha256: String,
    pub files: usize,
    pub payload_bytes: u64,
    pub payloads: Vec<Payload>,
}
#[derive(Clone, Debug)]
pub struct Rejected {
    pub source: PathBuf,
    pub reason: String,
}
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub archives: Vec<Archive>,
    pub rejected: Vec<Rejected>,
}
fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
/// Reads only explicit cache data; valid means D13B unsigned staging integrity.
/// Nothing here verifies a signature, installed version or authority to maintain.
pub fn inspect(root: &Path) -> io::Result<Report> {
    let directory = match OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(root)
    {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Report::default()),
        Err(e) => return Err(e),
    };
    let before = directory.metadata()?;
    let mut paths = vec![];
    // Bound all cache entries, including unrelated names: never allocate an
    // unbounded directory listing before deciding which files are archives.
    for entry in fs::read_dir(root)? {
        if paths.len() == MAX_ENTRIES {
            return Err(invalid(
                "PTF cache exceeds128 entries; no partial inventory",
            ));
        }
        paths.push(entry?.path());
    }
    paths.sort();
    let mut report = Report::default();
    let mut total = 0u64;
    for path in paths {
        let m = fs::symlink_metadata(&path)?;
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if m.is_dir() {
            report.rejected.push(Rejected {
                source: path,
                reason: "Legacy directory is not a verified canonical staging archive".into(),
            });
            continue;
        }
        if !(name.ends_with(".tar.gz") || name.ends_with(".tgz")) {
            continue;
        }
        total = total
            .checked_add(m.len())
            .ok_or_else(|| invalid("PTF cache byte overflow"))?;
        if total > MAX_BYTES {
            return Err(invalid(
                "PTF cache inspection byte budget exceeded; no partial inventory",
            ));
        }
        let result = l400_ptf_create::verify::verify(&path);
        match result {
            Ok(v) => {
                let after = fs::symlink_metadata(&path)?;
                if !after.is_file()
                    || after.nlink() != 1
                    || l400_ptf_create::metadata::stable(&m)
                        != l400_ptf_create::metadata::stable(&after)
                {
                    return Err(invalid(
                        "PTF cache archive identity changed during inspection",
                    ));
                }
                report.archives.push(Archive {source:path,package:PtfPackage {
                    id:v.id,name:v.name,version:v.version.clone(),origin_version:v.origin_version,target_version:v.version,
                    release_date:v.release_date,description:"Unsigned staging archive; requires independent trusted signature and reviewed application".into(),
                },archive_sha256:v.archive_sha256,files:v.files,payload_bytes:v.payload_bytes,payloads:v.payloads});
            }
            Err(e) => report.rejected.push(Rejected {
                source: path,
                reason: e.to_string(),
            }),
        }
    }
    let after = directory.metadata()?;
    if l400_ptf_create::metadata::stable(&before) != l400_ptf_create::metadata::stable(&after)
        || l400_ptf_create::metadata::stable(&after)
            != l400_ptf_create::metadata::stable(&fs::symlink_metadata(root)?)
    {
        return Err(invalid("PTF cache namespace changed during inspection"));
    }
    Ok(report)
}
#[cfg(test)]
mod tests;
