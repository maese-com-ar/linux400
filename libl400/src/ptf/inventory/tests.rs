use super::*;
use sha2::{Digest, Sha256};
use std::io::Write;
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn archive(root: &Path, name: &str, id: &str, origin: &str, target: &str) -> PathBuf {
    // In-memory synthetic archive only. Never invoke the writer's publication
    // path, /proc, extraction, installer or any payload.
    let options = l400_ptf_create::options::Options::parse(&[
        "--id".into(),
        id.into(),
        "--name".into(),
        "Fix \"read\" José".into(),
        "--origin-version".into(),
        origin.into(),
        "--target-version".into(),
        target.into(),
        "--release-date".into(),
        "2026-10-24".into(),
        "--files".into(),
        format!(
            "/unused/payload:{}:640",
            root.join("would-install").display()
        ),
        "--output".into(),
        "/unused/archive.tgz".into(),
    ])
    .unwrap();
    let manifest = l400_ptf_create::metadata::manifest(&options);
    let payload = b"synthetic bytes, never executed or installed\0";
    let checksums = format!(
        "{}  manifest.toml\n{}  files/payload\n",
        hex(&Sha256::digest(manifest.as_bytes())),
        hex(&Sha256::digest(payload))
    );
    let gzip = flate2::GzBuilder::new()
        .mtime(0)
        .write(vec![], flate2::Compression::default());
    let mut tar = tar::Builder::new(gzip);
    for (path, mode, bytes) in [
        ("manifest.toml", 0o644, manifest.as_bytes()),
        ("checksum.sha256", 0o644, checksums.as_bytes()),
        ("files/payload", 0o640, payload.as_slice()),
    ] {
        let mut header = tar::Header::new_gnu();
        header.set_size(bytes.len() as u64);
        header.set_mode(mode);
        header.set_uid(0);
        header.set_gid(0);
        header.set_mtime(0);
        header.set_entry_type(tar::EntryType::Regular);
        header.set_cksum();
        tar.append_data(&mut header, path, bytes).unwrap();
    }
    tar.finish().unwrap();
    let bytes = tar.into_inner().unwrap().finish().unwrap();
    let path = root.join(name);
    fs::write(&path, bytes).unwrap();
    path
}
#[test]
fn real_canonical_archives_feed_metadata_and_version_planning_without_any_application() {
    let root = tempfile::tempdir().unwrap();
    let a = archive(root.path(), "one.tar.gz", "PTF1", "A", "B");
    archive(root.path(), "two.tgz", "PTF2", "B", "C");
    let before = fs::read(&a).unwrap();
    let report = inspect(root.path()).unwrap();
    assert!(report.rejected.is_empty());
    assert_eq!(report.archives.len(), 2);
    let package = &report.archives[0].package;
    assert_eq!(package.name, "Fix \"read\" José");
    assert_eq!(package.origin_version, "A");
    assert_eq!(package.release_date, "2026-10-24");
    assert_eq!(report.archives[0].files, 1);
    assert_eq!(
        report.archives[0].archive_sha256,
        hex(&Sha256::digest(&before))
    );
    let scenario = crate::ptf::planning::Scenario::new("A").unwrap();
    let packages = report
        .archives
        .iter()
        .map(|a| a.package.clone())
        .collect::<Vec<_>>();
    let projected = scenario
        .preview_apply_chain(&packages)
        .unwrap()
        .project(&scenario)
        .unwrap();
    assert_eq!(projected.current_version(), "C");
    assert!(crate::ptf::apply_ptf("PTF1", true).is_err());
    assert!(crate::ptf::rollback_ptf("PTF1", true).is_err());
    assert!(crate::ptf::check_ptf("PTF1").is_err());
    assert_eq!(fs::read(a).unwrap(), before);
    assert!(!root.path().join("would-install").exists());
}
#[test]
fn corruption_legacy_directories_and_symlinks_are_visible_rejections_not_silently_valid_packages() {
    let root = tempfile::tempdir().unwrap();
    archive(root.path(), "good.tgz", "PTF1", "A", "B");
    let bad = archive(root.path(), "bad.tgz", "PTF2", "A", "B");
    let mut bytes = fs::read(&bad).unwrap();
    let n = bytes.len();
    bytes[n - 8] ^= 1;
    fs::write(&bad, bytes).unwrap();
    fs::create_dir(root.path().join("legacy")).unwrap();
    fs::write(
        root.path().join("legacy/manifest.toml"),
        b"[package]\nid = \"not-authenticated\"",
    )
    .unwrap();
    std::os::unix::fs::symlink("good.tgz", root.path().join("alias.tgz")).unwrap();
    fs::write(root.path().join("notes.txt"), b"unrelated cache note").unwrap();
    let report = inspect(root.path()).unwrap();
    assert_eq!(report.archives.len(), 1);
    assert_eq!(report.archives[0].package.id, "PTF1");
    assert_eq!(report.rejected.len(), 3);
    assert!(!root.path().join("would-install").exists());
}
#[test]
fn hardlinks_and_trailing_gzip_members_never_enter_the_valid_inventory() {
    let root = tempfile::tempdir().unwrap();
    let a = archive(root.path(), "original.tgz", "PTF1", "A", "B");
    fs::hard_link(a, root.path().join("hardlink.tgz")).unwrap();
    let b = archive(root.path(), "trailing.tgz", "PTF2", "A", "B");
    let mut file = OpenOptions::new().append(true).open(b).unwrap();
    file.write_all(b"unexpected trailing bytes").unwrap();
    drop(file);
    let report = inspect(root.path()).unwrap();
    assert!(report.archives.is_empty());
    assert_eq!(report.rejected.len(), 3);
}
#[test]
fn missing_cache_is_empty_but_unsafe_roots_and_listing_limits_do_not_return_partial_results() {
    let root = tempfile::tempdir().unwrap();
    assert!(
        inspect(&root.path().join("missing"))
            .unwrap()
            .archives
            .is_empty()
    );
    std::os::unix::fs::symlink(root.path(), root.path().join("link")).unwrap();
    assert!(inspect(&root.path().join("link")).is_err());
    fs::remove_file(root.path().join("link")).unwrap();
    for i in 0..=MAX_ENTRIES {
        fs::write(root.path().join(format!("note{i}")), b"").unwrap();
    }
    assert!(inspect(root.path()).is_err());
}
#[test]
fn byte_budget_is_checked_before_decompressing_or_claiming_a_partial_inventory() {
    let root = tempfile::tempdir().unwrap();
    let file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(root.path().join("too-large.tgz"))
        .unwrap();
    file.set_len(MAX_BYTES + 1).unwrap();
    drop(file);
    assert!(inspect(root.path()).is_err());
    assert!(!root.path().join("would-install").exists());
}

fn content_archive(root: &Path) -> (PathBuf, Vec<Payload>) {
    let long_name = "z".repeat(128);
    let long_destination = format!("/l400/{}/END", "界".repeat(1000));
    let data = [
        (
            "alpha".to_string(),
            "/l400/QGPL/A file".to_string(),
            0o755,
            b"review-only\0binary\xff".to_vec(),
        ),
        (
            "empty".to_string(),
            "/l400/QGPL/EMPTY".to_string(),
            0,
            vec![],
        ),
        (
            long_name,
            long_destination,
            0o640,
            b"never execute this payload".to_vec(),
        ),
    ];
    let mut args = vec![
        "--id".into(),
        "PTFREVIEW".into(),
        "--name".into(),
        "Content review".into(),
        "--origin-version".into(),
        "A".into(),
        "--target-version".into(),
        "B".into(),
        "--files".into(),
    ];
    args.extend(
        data.iter()
            .map(|(n, d, m, _)| format!("/unused/{n}:{d}:{m:o}")),
    );
    args.extend(["--output".into(), "/unused/review.tgz".into()]);
    let options = l400_ptf_create::options::Options::parse(&args).unwrap();
    let manifest = l400_ptf_create::metadata::manifest(&options);
    let mut checksums = format!(
        "{}  manifest.toml\n",
        hex(&Sha256::digest(manifest.as_bytes()))
    );
    let mut expected = vec![];
    for (n, d, m, b) in &data {
        let sha256 = hex(&Sha256::digest(b));
        checksums.push_str(&format!("{sha256}  files/{n}\n"));
        expected.push(Payload {
            name: n.clone(),
            destination: d.clone(),
            mode: *m,
            bytes: b.len() as u64,
            sha256,
        });
    }
    let gzip = flate2::GzBuilder::new()
        .mtime(0)
        .write(vec![], flate2::Compression::default());
    let mut tar = tar::Builder::new(gzip);
    let mut append = |path: &str, mode: u32, bytes: &[u8]| {
        let mut h = tar::Header::new_gnu();
        h.set_size(bytes.len() as u64);
        h.set_mode(mode);
        h.set_uid(0);
        h.set_gid(0);
        h.set_mtime(0);
        h.set_entry_type(tar::EntryType::Regular);
        h.set_cksum();
        tar.append_data(&mut h, path, bytes).unwrap();
    };
    append("manifest.toml", 0o644, manifest.as_bytes());
    append("checksum.sha256", 0o644, checksums.as_bytes());
    for (n, _, m, b) in &data {
        append(&format!("files/{n}"), *m, b);
    }
    tar.finish().unwrap();
    let bytes = tar.into_inner().unwrap().finish().unwrap();
    let path = root.join("review.tgz");
    fs::write(&path, &bytes).unwrap();
    // Optional evidence only, not a writer invocation or publication mechanism.
    if let Some(dir) = std::env::var_os("L400_NATIVE_EVIDENCE_DIR") {
        fs::write(
            Path::new(&dir).join("ptf-content-fixture.hex"),
            hex(&bytes) + "\n",
        )
        .unwrap();
    }
    (path, expected)
}
#[test]
fn observed_payload_inventory_preserves_actual_header_modes_full_destinations_and_hashes() {
    let root = tempfile::tempdir().unwrap();
    let (path, expected) = content_archive(root.path());
    let before = fs::read(&path).unwrap();
    let report = inspect(root.path()).unwrap();
    assert!(report.rejected.is_empty());
    let a = &report.archives[0];
    assert_eq!(a.payloads, expected);
    assert_eq!(a.files, a.payloads.len());
    assert_eq!(
        a.payload_bytes,
        a.payloads.iter().map(|p| p.bytes).sum::<u64>()
    );
    assert_eq!(a.archive_sha256, hex(&Sha256::digest(&before)));
    assert_eq!(fs::read(&path).unwrap(), before);
    assert!(crate::ptf::apply_ptf(&a.package.id, true).is_err());
    assert!(crate::ptf::rollback_ptf(&a.package.id, true).is_err());
    assert!(crate::ptf::check_ptf(&a.package.id).is_err());
}
#[test]
fn late_corruption_never_exposes_a_partial_payload_review() {
    let root = tempfile::tempdir().unwrap();
    let (path, _) = content_archive(root.path());
    let mut bytes = fs::read(&path).unwrap();
    let n = bytes.len();
    bytes[n - 8] ^= 1;
    fs::write(&path, &bytes).unwrap();
    assert!(l400_ptf_create::verify::verify(&path).is_err());
    let report = inspect(root.path()).unwrap();
    assert!(report.archives.is_empty());
    assert_eq!(report.rejected.len(), 1);
    assert_eq!(fs::read(path).unwrap(), bytes);
}
