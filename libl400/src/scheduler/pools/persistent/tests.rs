use super::*;
use crate::scheduler::{pools::PoolManager, tests::fixture};
fn setup() -> (tempfile::TempDir, Scheduler, FileBackend, PoolRef) {
    let (root, scheduler) = fixture(2);
    let backend = FileBackend::open(&root.path().join("pools")).unwrap();
    let mut manager = PoolManager::new(scheduler, backend).unwrap();
    let policy = PoolPolicy::try_from(&crate::cgroup::CgroupParams::default()).unwrap();
    let identity = manager.create_pool("SYSTEM", None, policy).unwrap();
    let (scheduler, backend) = manager.into_parts();
    (root, scheduler, backend, identity)
}
#[test]
fn configuration_roundtrip_reopens_metadata_without_reopening_scheduler_or_replay() {
    let (root, scheduler, backend, identity) = setup();
    let before = backend.load().unwrap();
    let saved = fs::read(root.path().join("pools/state.json")).unwrap();
    drop(backend);
    let backend = FileBackend::open(&root.path().join("pools")).unwrap();
    let manager = PoolManager::new(scheduler, backend).unwrap();
    assert_eq!(manager.snapshot().unwrap(), before);
    assert!(
        manager
            .snapshot()
            .unwrap()
            .pools()
            .contains_key(&identity.name)
    );
    assert_eq!(
        fs::read(root.path().join("pools/state.json")).unwrap(),
        saved
    );
}
#[test]
fn unsupported_duplicate_or_unknown_metadata_is_rejected_without_rewriting_it() {
    let (root, _scheduler, backend, _) = setup();
    let bytes = fs::read(root.path().join("pools/state.json")).unwrap();
    drop(backend);
    let valid: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    for index in 0..4 {
        let mut bad = valid.clone();
        match index {
            0 => bad["version"] = 2.into(),
            1 => {
                let p = bad["pools"][0].clone();
                bad["pools"].as_array_mut().unwrap().push(p);
            }
            2 => bad["unrecognized"] = true.into(),
            _ => bad["pools"][0]["policy"]["limits"]["cpu_period_us"] = 0.into(),
        }
        let bytes = serde_json::to_vec(&bad).unwrap();
        fs::write(root.path().join("pools/state.json"), &bytes).unwrap();
        assert!(FileBackend::open(&root.path().join("pools")).is_err());
        assert_eq!(
            fs::read(root.path().join("pools/state.json")).unwrap(),
            bytes
        );
    }
}
#[test]
fn external_change_poisoning_is_sticky_without_adopting_or_retrying_a_write() {
    let (root, _scheduler, mut backend, _) = setup();
    let before = backend.load().unwrap();
    let path = root.path().join("pools/state.json");
    let original = fs::read(&path).unwrap();
    fs::write(&path, b"{}").unwrap();
    assert!(backend.load().is_err());
    // Restoring bytes does not clear this owner's failure or infer commit status.
    fs::write(&path, &original).unwrap();
    assert!(backend.load().is_err());
    let mut candidate = before.clone();
    candidate.revision += 1;
    assert!(
        backend
            .compare_exchange(before.revision(), candidate)
            .is_err()
    );
    assert_eq!(fs::read(path).unwrap(), original);
}
#[test]
fn existing_directory_without_metadata_is_not_reinitialized_as_an_empty_store() {
    let root = tempfile::tempdir().unwrap();
    let directory = root.path().join("pools");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&directory)
        .unwrap();
    assert!(FileBackend::open(&directory).is_err());
    assert!(!directory.join("state.json").exists());
}
