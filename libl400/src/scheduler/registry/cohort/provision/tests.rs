//! Own finite artifact directories. No installed paths, runtime, signals, induced
//! crash, journal/recovery, replay, sockets or execution of stored commands/PIDs.
use super::*;
use crate::scheduler::registry::Reference;
use std::sync::{Arc, atomic::AtomicBool};
fn input() -> Input {
    serde_json::from_str(include_str!(
        "../../../../../tests/fixtures/job-registry-cohort.json"
    ))
    .unwrap()
}
#[test]
fn catalog_definitions_share_the_selected_generation_and_cannot_be_omitted_or_partially_replaced() {
    let (_parent, path) = root();
    let mut store = Store::create(&path).unwrap();
    let old = store
        .provision(&Prepared::from_input(input()).unwrap(), None)
        .unwrap();
    let old_bytes = all_files(&path.join(&old.generation));
    let full = super::super::catalog::tests::input();
    let prepared = Prepared::from_input(full.clone()).unwrap();
    let selected = store.provision(&prepared, Some(&old)).unwrap();
    assert_eq!(selected.revision, 2);
    let output = store.selected().unwrap().unwrap();
    assert_eq!(output.candidate().candidate_version, 2);
    let definitions: Vec<super::super::catalog::Definition> =
        serde_json::from_str(output.candidate().catalog.as_deref().unwrap()).unwrap();
    assert_eq!(definitions.len(), 4);
    assert_eq!(
        output.registry().snapshot().jobs[&3]
            .policy
            .as_ref()
            .unwrap()
            .class
            .spec,
        "APP/RTGCLS"
    );
    assert_eq!(all_files(&path.join(&old.generation)), old_bytes);
    assert_eq!(all_files(&path.join(&selected.generation)).len(), 5);
    let all = all_files(&path);
    assert!(
        store
            .provision(&Prepared::from_input(input()).unwrap(), Some(&selected))
            .is_err()
    );
    assert_eq!(all_files(&path), all);
    assert_eq!(store.choice().unwrap(), Some(selected.clone()));
    let mut bad = full;
    bad.catalog = Some("[]".into());
    assert!(Prepared::from_input(bad).is_err());
    assert_eq!(all_files(&path), all);
    fs::remove_file(path.join(&selected.generation).join("catalog.json")).unwrap();
    assert!(store.selected().is_err());
    assert!(store.choice().is_err());
    // No reopen/recovery or repair after the rejected selected generation.
}
fn changed() -> Input {
    let mut i = input();
    let mut s: serde_json::Value = serde_json::from_str(&i.scheduler).unwrap();
    s["queues"]["WORK"]["max_active"] = 3.into();
    i.scheduler = s.to_string();
    i
}
fn root() -> (tempfile::TempDir, PathBuf) {
    let parent = tempfile::tempdir().unwrap();
    let root = parent.path().join("candidate-package");
    (parent, root)
}
fn all_files(path: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut result = vec![];
    for e in fs::read_dir(path).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            result.extend(all_files(&p));
        } else {
            result.push((p.clone(), fs::read(&p).unwrap()));
        }
    }
    result.sort();
    result
}
#[test]
fn real_three_document_provision_selection_and_successful_handoff_feed_typed_consumer() {
    let (_parent, path) = root();
    let before = input();
    let prepared = Prepared::from_input(before.clone()).unwrap();
    let mut store = Store::create(&path).unwrap();
    assert!(store.choice().unwrap().is_none());
    let first = store.provision(&prepared, None).unwrap();
    assert_eq!(first.revision, 1);
    let selected = store.selected().unwrap().unwrap();
    let q = Reference::new("QSYS/WORK", "qid").unwrap();
    let view = crate::service::JobQueueView::from_registry(selected.registry(), &q).unwrap();
    assert_eq!(view.max_active, 2);
    assert_eq!(
        selected.candidate().directory.domain,
        before.directory.domain
    );
    assert_eq!(selected.candidate().directory.device, 17);
    assert_eq!(
        selected.registry().snapshot().jobs[&3]
            .process
            .as_ref()
            .unwrap()
            .pid,
        424242
    );
    assert_eq!(selected.registry().snapshot().jobs.len(), 6);
    let first_bytes = all_files(&path.join(&first.generation));
    let second = store
        .provision(&Prepared::from_input(changed()).unwrap(), Some(&first))
        .unwrap();
    assert_eq!(second.revision, 2);
    assert_ne!(first.generation, second.generation);
    assert_eq!(all_files(&path.join(&first.generation)), first_bytes);
    let selected = store.selected().unwrap().unwrap();
    assert_eq!(
        crate::service::JobQueueView::from_registry(selected.registry(), &q)
            .unwrap()
            .max_active,
        3
    );
    let sessions = selected.candidate().sessions.clone();
    let pools = selected.candidate().pools.clone();
    drop(store); // Normal successful owner handoff, not recovery after failure.
    let mut reader = Store::open(&path).unwrap();
    let selected = reader.selected().unwrap().unwrap();
    assert_eq!(selected.choice, second);
    assert_eq!(selected.candidate().sessions, sessions);
    assert_eq!(selected.candidate().pools, pools);
    assert!(!path.join("state.json").exists());
    assert!(!path.join(".scheduler").exists());
    if let Ok(dir) = std::env::var("L400_REGISTRY_EVIDENCE_DIR") {
        fs::write(
            Path::new(&dir).join("selected-cohort.json"),
            serde_json::to_vec_pretty(selected.candidate()).unwrap(),
        )
        .unwrap();
    }
}
#[test]
fn stale_expected_selection_and_invalid_input_do_not_write_or_silently_retarget() {
    let (_p, path) = root();
    let mut store = Store::create(&path).unwrap();
    let p = Prepared::from_input(input()).unwrap();
    let first = store.provision(&p, None).unwrap();
    let before = all_files(&path);
    assert_eq!(
        store
            .provision(&Prepared::from_input(changed()).unwrap(), None)
            .unwrap_err()
            .kind(),
        io::ErrorKind::WouldBlock
    );
    assert_eq!(all_files(&path), before);
    assert_eq!(store.choice().unwrap(), Some(first));
    let mut bad = input();
    bad.sessions = "{}".into();
    assert!(Prepared::from_input(bad).is_err());
    assert_eq!(all_files(&path), before);
}
#[test]
fn selector_commit_errors_before_or_after_acknowledged_rename_stop_access_without_retry_or_replay()
{
    for after in [false, true] {
        let (_p, path) = root();
        let mut store = Store::create(&path).unwrap();
        let first = store
            .provision(&Prepared::from_input(input()).unwrap(), None)
            .unwrap();
        let old = fs::read(path.join("selected.json")).unwrap();
        let mut calls = 0;
        let result = store.provision_with(
            &Prepared::from_input(changed()).unwrap(),
            Some(&first),
            |path, bytes| {
                calls += 1;
                if after {
                    crate::persistence::atomic_write(path, bytes, 0o600)?;
                }
                Err(io::Error::other(
                    "synthetic commit confirmation error; no crash",
                ))
            },
        );
        assert!(result.is_err());
        assert_eq!(calls, 1);
        let observed = fs::read(path.join("selected.json")).unwrap();
        assert_eq!(observed == old, !after);
        assert!(store.choice().is_err());
        assert!(store.selected().is_err());
        assert!(
            store
                .provision(&Prepared::from_input(changed()).unwrap(), Some(&first))
                .is_err()
        );
        assert_eq!(fs::read(path.join("selected.json")).unwrap(), observed);
        // Do not reopen, infer an outcome, rollback or replay after this error.
    }
}
#[test]
fn cooperative_cancel_before_writes_preserves_selection_and_all_files() {
    let (_p, path) = root();
    let mut store = Store::create(&path).unwrap();
    let p = Prepared::from_input(input()).unwrap();
    let first = store.provision(&p, None).unwrap();
    let before = all_files(&path);
    crate::cancellation::scope(Arc::new(AtomicBool::new(true)), || {
        assert_eq!(
            store
                .provision(&Prepared::from_input(changed()).unwrap(), Some(&first))
                .unwrap_err()
                .kind(),
            io::ErrorKind::Interrupted
        )
    });
    assert_eq!(all_files(&path), before);
    assert_eq!(store.choice().unwrap(), Some(first));
}
#[test]
fn a_single_owner_lock_and_exact_marker_prevent_adoption_of_unrelated_roots() {
    let (_p, path) = root();
    let mut store = Store::create(&path).unwrap();
    assert!(Store::open(&path).is_err());
    assert!(Store::create(&path).is_err());
    assert!(store.choice().unwrap().is_none());
    let unrelated = tempfile::tempdir().unwrap();
    fs::write(unrelated.path().join("state.json"), b"keep").unwrap();
    assert!(Store::open(unrelated.path()).is_err());
    assert!(!unrelated.path().join(".cohort.lock").exists());
    assert_eq!(
        fs::read(unrelated.path().join("state.json")).unwrap(),
        b"keep"
    );
    create_file(
        &unrelated.path().join("package.json"),
        &serde_json::to_vec(&Marker {
            version: 1,
            kind: KIND.into(),
        })
        .unwrap(),
    )
    .unwrap();
    assert!(Store::open(unrelated.path()).is_err());
    assert!(!unrelated.path().join(".cohort.lock").exists());
}
#[test]
fn corrupt_missing_aliased_or_noncanonical_generation_never_produces_partial_selected_data() {
    for kind in ["missing", "digest", "alias", "extra", "selector-duplicate"] {
        let (_p, path) = root();
        let mut store = Store::create(&path).unwrap();
        let first = store
            .provision(&Prepared::from_input(input()).unwrap(), None)
            .unwrap();
        let file = path.join(&first.generation).join("sessions.json");
        match kind {
            "missing" => {
                fs::remove_file(&file).unwrap();
            }
            "digest" => {
                OpenOptions::new()
                    .append(true)
                    .open(&file)
                    .unwrap()
                    .write_all(b" ")
                    .unwrap();
            }
            "alias" => {
                let saved = path.parent().unwrap().join("saved-sessions.json");
                fs::rename(&file, &saved).unwrap();
                std::os::unix::fs::symlink(saved, &file).unwrap();
            }
            "extra" => {
                fs::write(file.with_file_name("unexpected"), b"own fixture").unwrap();
            }
            _ => {
                let p = path.join("selected.json");
                let bytes = fs::read_to_string(&p)
                    .unwrap()
                    .replacen('{', "{\"version\":1,", 1);
                fs::write(p, bytes).unwrap();
            }
        }
        assert!(store.selected().is_err(), "{kind}");
        assert!(store.choice().is_err());
    }
}
#[test]
fn external_selector_change_is_not_adopted_even_when_it_names_a_valid_generation() {
    let (_p, path) = root();
    let mut store = Store::create(&path).unwrap();
    let first = store
        .provision(&Prepared::from_input(input()).unwrap(), None)
        .unwrap();
    let bytes = serde_json::to_vec(&Selector {
        version: 1,
        kind: KIND.into(),
        choice: Choice {
            revision: 9,
            generation: first.generation.clone(),
        },
    })
    .unwrap();
    crate::persistence::atomic_write(&path.join("selected.json"), &bytes, 0o600).unwrap();
    assert!(store.selected().is_err());
    assert_eq!(fs::read(path.join("selected.json")).unwrap(), bytes);
}
