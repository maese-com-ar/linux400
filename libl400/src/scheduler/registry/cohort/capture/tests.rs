//! Own private data fixtures and artifact packages. No Session, Manager,
//! catalog publication, log writer, processes, recovery, signals or host policy.
use super::super::provision::{Prepared, Store};
use super::*;
use serde_json::Value;
use std::{
    io::Write,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
};
struct Fixture {
    temp: tempfile::TempDir,
    root: PathBuf,
    input: Input,
}
fn attrs(path: &Path, kind: &str, id: &str) {
    for (key, value) in [
        ("user.l400.objtype", kind),
        ("user.l400.id", id),
        ("user.l400.auth", "*PUBLIC:*USE"),
    ] {
        xattr::set(path, key, value.as_bytes()).unwrap();
    }
}
fn write(path: &Path, bytes: &[u8]) {
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .unwrap();
    f.write_all(bytes).unwrap();
}
fn event(n: u64) -> String {
    format!(
        "{{\"sequence\":{n},\"request\":{},\"command\":\"CALL\",\"depth\":0,\"code\":{},\"reference\":null}}",
        if n % 2 == 1 { n } else { n - 1 },
        if n % 2 == 1 { "null" } else { "\"CPF0000\"" }
    )
}
impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("source");
        for p in [
            &root,
            &root.join("APP"),
            &root.join("QSYS"),
            &root.join(".scheduler"),
            &root.join(".scheduler/logs"),
        ] {
            fs::DirBuilder::new()
                .mode(if p == &root { 0o755 } else { 0o700 })
                .create(p)
                .unwrap();
        }
        // Synthetic root only; its TempDir parent stays0700. Ensure the test
        // actually exercises0755 despite the executor's inherited umask.
        fs::set_permissions(&root, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(fs::metadata(&root).unwrap().mode() & 0o777, 0o755);
        attrs(&root.join("APP"), "*LIB", "lib-app");
        attrs(&root.join("QSYS"), "*LIB", "lib-qsys");
        let mut input: Input = serde_json::from_str(include_str!(
            "../../../../../tests/fixtures/job-registry-catalog-cohort.json"
        ))
        .unwrap();
        let definitions: Vec<catalog::Definition> =
            serde_json::from_str(input.catalog.as_deref().unwrap()).unwrap();
        for d in definitions {
            let path = root.join(&d.reference.spec);
            write(&path, d.payload.as_bytes());
            attrs(
                &path,
                match d.kind {
                    catalog::Kind::Class => "*CLS",
                    catalog::Kind::Jobd => "*JOBD",
                    catalog::Kind::Routing => "*RTGE",
                },
                &d.reference.id,
            );
        }
        for (name, kind, id) in [("SBS", "*SBSD", "sid"), ("WORK", "*JOBQ", "qid")] {
            let path = root.join("QSYS").join(name);
            write(&path, b"synthetic object payload");
            attrs(&path, kind, id);
        }
        let metadata = fs::metadata(root.join(".scheduler")).unwrap();
        input.directory = Directory {
            domain: root.join(".scheduler"),
            device: metadata.dev(),
            inode: metadata.ino(),
        };
        let mut sessions: Value = serde_json::from_str(&input.sessions).unwrap();
        sessions["device"] = metadata.dev().into();
        sessions["inode"] = metadata.ino().into();
        input.sessions = sessions.to_string();
        let mut pools: Value = serde_json::from_str(&input.pools).unwrap();
        pools["domain"] = input.directory.domain.to_str().unwrap().into();
        input.pools = pools.to_string();
        let logs = root.join(".scheduler/logs");
        write(&logs.join("3.events.json"),format!("{{\"version\":1,\"number\":3,\"session\":\"0123456789abcdef0123456789abcdef\",\"events\":[{},{}]}}",event(1),event(2)).as_bytes());
        write(
            &logs.join("3.0123456789abcdef0123456789abcdef.native-output"),
            b"raw\0\xffoutput\n",
        );
        write(&logs.join("3.log"), b"synthetic final observation\n");
        write(&logs.join("1.log"), b"cancelled observation\n");
        Self { temp, root, input }
    }
    fn package(&self) -> PathBuf {
        self.temp.path().join("package")
    }
}
#[test]
fn actual_capture_preparation_and_single_selector_preserve_complete_source_bytes_and_metadata() {
    let f = Fixture::new();
    let captured = Capture::from_root(&f.root, f.input.clone()).unwrap();
    let original = captured.archive.clone();
    let input_hash = crate::spool::digest(f.input.scheduler.as_bytes());
    let prepared = Prepared::from_capture(captured).unwrap();
    assert_eq!(prepared.candidate().input_sha256.scheduler, input_hash);
    assert!(
        prepared
            .check_destination(&f.root.join("must-not-create"))
            .is_err()
    );
    assert!(!f.root.join("must-not-create").exists());
    let mut store = Store::create(&f.package()).unwrap();
    let choice = store.provision(&prepared, None).unwrap();
    let selected = store.selected().unwrap().unwrap();
    assert_eq!(selected.choice, choice);
    assert_eq!(selected.source(), Some(&original.inventory));
    assert_eq!(selected.candidate().candidate_version, 2);
    let manifest: Value = serde_json::from_slice(
        &fs::read(f.package().join(&choice.generation).join("manifest.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(manifest["version"], 3);
    for (hash, bytes) in &original.blobs {
        assert_eq!(
            fs::read(
                f.package()
                    .join(&choice.generation)
                    .join("source-blobs")
                    .join(hash)
            )
            .unwrap(),
            *bytes
        );
    }
    assert_eq!(
        Capture::from_root(&f.root, f.input.clone())
            .unwrap()
            .archive,
        original
    );
    // Reopening a successfully committed artifact package is a normal handoff,
    // not installed runtime/history recovery. It never consults the old source.
    drop(store);
    fs::write(
        f.root.join(".scheduler/logs/3.log"),
        b"later source observation",
    )
    .unwrap();
    let mut reader = Store::open(&f.package()).unwrap();
    assert_eq!(
        reader.selected().unwrap().unwrap().source(),
        Some(&original.inventory)
    );
    let input = Input {
        catalog: prepared.candidate().catalog.clone(),
        directory: prepared.candidate().directory.clone(),
        scheduler: prepared.candidate().scheduler.clone(),
        sessions: prepared.candidate().sessions.clone(),
        pools: prepared.candidate().pools.clone(),
    };
    assert!(
        reader
            .provision(&Prepared::from_input(input).unwrap(), Some(&choice))
            .is_err()
    );
    for dir in [
        ".catalog-pending",
        ".catalog-stage",
        ".catalog-audit",
        ".jobs",
    ] {
        assert!(!f.root.join(dir).exists());
    }
}
#[test]
fn source_drift_and_authority_or_identity_change_fail_before_artifact_publication() {
    let f = Fixture::new();
    let c = Capture::from_root(&f.root, f.input.clone()).unwrap();
    fs::write(f.root.join(".scheduler/logs/3.log"), b"new observation").unwrap();
    assert!(Prepared::from_capture(c).is_err());
    assert!(!f.package().exists());
    let f = Fixture::new();
    xattr::set(
        f.root.join("APP/DESC"),
        "user.l400.auth",
        b"*PUBLIC:*EXCLUDE",
    )
    .unwrap();
    assert!(Capture::from_root(&f.root, f.input.clone()).is_err());
    assert!(!f.package().exists());
    let f = Fixture::new();
    xattr::set(f.root.join("QSYS/WORK"), "user.l400.id", b"replacement").unwrap();
    assert!(Capture::from_root(&f.root, f.input.clone()).is_err());
}
#[test]
fn unknown_alias_unbound_and_extra_page_entries_are_not_dropped_or_adopted() {
    for name in [
        ".job-history-page-123.tmp",
        "99.log",
        "3.ffffffffffffffffffffffffffffffff.native-output",
        "3.events.page-0000.json",
    ] {
        let f = Fixture::new();
        write(
            &f.root.join(".scheduler/logs").join(name),
            b"own unsupported fixture",
        );
        assert!(
            Capture::from_root(&f.root, f.input.clone()).is_err(),
            "{name}"
        );
        assert!(!f.package().exists());
    }
    let f = Fixture::new();
    std::os::unix::fs::symlink(
        f.root.join("APP/DESC"),
        f.root.join(".scheduler/logs/3.log-alias"),
    )
    .unwrap();
    assert!(Capture::from_root(&f.root, f.input.clone()).is_err());
    let f = Fixture::new();
    let c = Capture::from_root(&f.root, f.input.clone()).unwrap();
    let mut bad = c.archive.clone();
    bad.inventory
        .entries
        .get_mut("catalog/APP/DESC")
        .unwrap()
        .attributes
        .insert("user.l400.id".into(), b"changed".to_vec());
    assert!(bad.validate(c.candidate()).is_err());
    let mut invalid_metadata = c.archive.clone();
    invalid_metadata
        .inventory
        .entries
        .get_mut("catalog/APP/DESC")
        .unwrap()
        .attributes
        .insert("user.l400.\0".into(), b"invalid name".to_vec());
    assert!(invalid_metadata.validate(c.candidate()).is_err());
    let mut bad = c.archive.clone();
    bad.blobs.insert("a".repeat(64), b"unreferenced".to_vec());
    assert!(bad.validate(c.candidate()).is_err());
}
#[test]
fn exact_retained_page_prefix_uses_the_existing_comparison_without_history_writing() {
    let f = Fixture::new();
    let events = (1..=1024).map(event).collect::<Vec<_>>().join(",");
    let header = format!(
        "{{\"version\":1,\"number\":3,\"session\":\"0123456789abcdef0123456789abcdef\",\"events\":[{events}]}}"
    );
    fs::write(
        f.root.join(".scheduler/logs/3.events.json"),
        header.as_bytes(),
    )
    .unwrap();
    let page = format!(
        "{{\"version\":1,\"job\":3,\"session\":\"0123456789abcdef0123456789abcdef\",\"number\":0,\"events\":[{events}]}}"
    );
    let path = f.root.join(".scheduler/logs/3.events.page-0000.json");
    write(&path, page.as_bytes());
    let captured = Capture::from_root(&f.root, f.input.clone()).unwrap();
    assert_eq!(
        captured.archive.blobs[&crate::spool::digest(page.as_bytes())],
        page.as_bytes()
    );
    fs::write(path, format!("{page} ")).unwrap();
    assert!(Capture::from_root(&f.root, f.input.clone()).is_err()); // no repair/replay
}
#[test]
fn missing_corrupt_or_extra_frozen_blob_never_yields_a_partial_selection() {
    let f = Fixture::new();
    let prepared =
        Prepared::from_capture(Capture::from_root(&f.root, f.input.clone()).unwrap()).unwrap();
    let mut store = Store::create(&f.package()).unwrap();
    let selected = store.provision(&prepared, None).unwrap();
    let path = f.package().join(&selected.generation).join("source-blobs");
    write(&path.join("a".repeat(64)), b"own extra blob");
    assert!(store.selected().is_err());
    assert!(store.choice().is_err());
}

#[test]
fn cumulative_source_capacity_is_enforced_during_collection_without_truncating_sparse_fixtures() {
    let mut f = Fixture::new();
    let mut sessions: Value = serde_json::from_str(&f.input.sessions).unwrap();
    let mut binding = sessions["bindings"][0].clone();
    binding["number"] = 4.into();
    binding["session"] = "f".repeat(32).into();
    sessions["bindings"].as_array_mut().unwrap().push(binding);
    f.input.sessions = sessions.to_string();
    let a = f
        .root
        .join(".scheduler/logs/3.0123456789abcdef0123456789abcdef.native-output");
    let b = f.root.join(format!(
        ".scheduler/logs/4.{}.native-output",
        "f".repeat(32)
    ));
    write(&b, b"own sparse synthetic output");
    Capture::from_root(&f.root, f.input.clone()).unwrap();
    for path in [&a, &b] {
        OpenOptions::new()
            .write(true)
            .open(path)
            .unwrap()
            .set_len(9 * 1024 * 1024)
            .unwrap();
    }
    let error = Capture::from_root(&f.root, f.input.clone()).err().unwrap();
    assert!(error.to_string().contains("oversized source capture entry"));
    assert_eq!(fs::metadata(a).unwrap().len(), 9 * 1024 * 1024);
    assert_eq!(fs::metadata(b).unwrap().len(), 9 * 1024 * 1024);
    assert!(!f.package().exists());
}
