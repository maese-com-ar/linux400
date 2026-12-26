//! Canonical unsigned staging data; no filesystem writes or authorization.
use crate::options::Options;
use std::fs::Metadata;
use std::os::unix::fs::MetadataExt;
pub const MAX_FILE: u64 = 256 * 1024 * 1024;
pub const MAX_TOTAL: u64 = 512 * 1024 * 1024;
pub const MAX_ARCHIVE: u64 = MAX_TOTAL + 1024 * 1024;
// Distribution cap in decimal bytes. The staging format is intentionally smaller.
const _: () =
    assert!(MAX_FILE <= MAX_TOTAL && MAX_TOTAL <= MAX_ARCHIVE && MAX_ARCHIVE <= 2_000_000_000);

fn quoted(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}
pub fn stable(metadata: &Metadata) -> (u64, u64, u64, i64, i64, i64, i64) {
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
pub fn manifest(options: &Options) -> String {
    let mut manifest = format!(
        "[package]\nid = {}\nname = {}\nversion = {}\norigin_version = {}\nrelease_date = {}\ndescription = \"Unsigned staging archive; requires independent trusted signature and reviewed application\"\n\n[files]\n",
        quoted(&options.id),
        quoted(&options.name),
        quoted(&options.target),
        quoted(&options.origin),
        quoted(&options.release_date)
    );
    for input in &options.files {
        manifest.push_str(&format!(
            "{} = {}\n",
            quoted(&input.name),
            quoted(&input.destination)
        ));
    }
    manifest
}
