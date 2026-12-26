use super::*;
use crate::data;
use std::{os::unix::fs::symlink, sync::Arc};

struct Recovery(Option<bool>);
fn stamp_tx() -> RestoreTransaction {
    RestoreTransaction {
        cluster: 801,
        database: 90,
        xid: 1123,
    }
}
impl Engine for Recovery {
    fn library_restore_committed(&self, tx: &RestoreTransaction) -> data::Result<bool> {
        assert_eq!(tx, &stamp_tx());
        self.0
            .ok_or_else(|| data::Error::Invalid("Uncertain SQL decision".into()))
    }
    fn open_session(
        self: Arc<Self>,
        _: crate::service::DataAuthority,
    ) -> data::Result<Box<dyn data::JobSession>> {
        panic!("Recovery precedes admission")
    }
}

fn directory(path: &Path) {
    fs::DirBuilder::new().mode(0o700).create(path).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
}

fn prepared() -> tempfile::TempDir {
    let root = crate::component_backup::private_stage().tempdir().unwrap();
    let staging = root.path().join(".save-files/staged");
    directory(&root.path().join(".catalog-pending"));
    directory(&root.path().join(".save-files"));
    directory(&staging);
    for path in [root.path().join("A"), staging.join("A")] {
        directory(&path);
        xattr::set(&path, "user.l400.objtype", b"*LIB").unwrap();
        xattr::set(
            &path,
            crate::object::L400_ID_ATTR,
            b"1234567890abcdef1234567890abcdef",
        )
        .unwrap();
    }
    let member = staging.join("A/ONE");
    fs::write(&member, b"retained").unwrap();
    xattr::set(&member, "user.l400.objtype", b"*DTAARA").unwrap();
    let plan = Plan::inspect(root.path(), &staging, "A").unwrap();
    let accounts = Accounts::capture(
        &[],
        &FileSet {
            library: "A".into(),
            selected: None,
            files: Vec::new(),
        },
    )
    .unwrap();
    plan.prepare(root.path(), &staging, &stamp_tx(), &accounts)
        .unwrap();
    assert!(pending(root.path()).unwrap());
    assert!(crate::service::filesystem::pending(root.path()).unwrap());
    assert!(crate::service::require_component_catalog_ready(root.path()).is_err());
    root
}

#[test]
fn evidence_remains_unpublished_without_a_decision_then_recovers_once() {
    let root = prepared();
    let root = root.path();
    assert!(reconcile(root, None).is_err());
    assert!(reconcile(root, Some(&Recovery(None))).is_err());
    assert!(pending(root).unwrap());
    assert!(!root.join("A/ONE").exists());
    reconcile(root, Some(&Recovery(Some(true)))).unwrap();
    assert_eq!(fs::read(root.join("A/ONE")).unwrap(), b"retained");
    assert!(!pending(root).unwrap());
    assert!(!crate::service::filesystem::pending(root).unwrap());
    crate::service::require_component_catalog_ready(root).unwrap();
    // No decision can be applied again.
    reconcile(root, Some(&Recovery(Some(false)))).unwrap();
    assert_eq!(fs::read(root.join("A/ONE")).unwrap(), b"retained");
}

#[test]
fn interrupted_after_directory_rename_checks_the_exact_generation() {
    for changed in [false, true] {
        let root = prepared();
        let root = root.path();
        fs::rename(root.join(PENDING).join("A"), root.join("A")).unwrap();
        if changed {
            xattr::set(root.join("A/ONE"), "user.l400.changed", b"yes").unwrap();
        }
        assert!(reconcile(root, Some(&Recovery(Some(false)))).is_err());
        assert_eq!(
            reconcile(root, Some(&Recovery(Some(true)))).is_err(),
            changed
        );
        assert_eq!(pending(root).unwrap(), changed);
        assert_eq!(fs::read(root.join("A/ONE")).unwrap(), b"retained");
    }
}

#[test]
fn committed_restore_cannot_adopt_a_different_profile_binding() {
    let root = prepared();
    let root = root.path();
    let stage = root.join(PENDING);
    let mut decision = read(&stage).unwrap();
    let name = crate::identity::user_name(unsafe { libc::geteuid() })
        .unwrap()
        .unwrap();
    assert!(crate::identity::named_account(&name).unwrap().is_some());
    decision.accounts.profiles.push((name, None));
    let data = serde_json::to_vec(&decision).unwrap();
    let mut file = File::create(stage.join(RECORD)).unwrap();
    writeln!(file, "{}", digest(&data)).unwrap();
    file.write_all(&data).unwrap();
    drop(file);
    assert!(reconcile(root, Some(&Recovery(Some(true)))).is_err());
    assert!(pending(root).unwrap());
    assert!(!root.join("A/ONE").exists());
}

#[test]
fn a_confirmed_abort_keeps_the_old_empty_library() {
    let root = prepared();
    let root = root.path();
    let ino = fs::metadata(root.join("A")).unwrap().ino();
    reconcile(root, Some(&Recovery(Some(false)))).unwrap();
    assert!(!pending(root).unwrap());
    assert_eq!(fs::metadata(root.join("A")).unwrap().ino(), ino);
    assert!(fs::read_dir(root.join("A")).unwrap().next().is_none());
}

#[test]
fn no_implicit_adoption_of_a_changed_transaction_payload_or_destination() {
    for fault in 0..6 {
        let root = prepared();
        let root = root.path();
        let stage = root.join(PENDING);
        match fault {
            0 => fs::write(stage.join(RECORD), b"truncated").unwrap(),
            1 => fs::write(stage.join("A/ONE"), b"replaced").unwrap(),
            2 => fs::write(root.join("A/OTHER"), b"live").unwrap(),
            3 => symlink(root.join("A"), stage.join("A/LINK")).unwrap(),
            4 => fs::hard_link(stage.join("A/ONE"), root.join("alias")).unwrap(),
            _ => fs::write(stage.join("EXTRA"), b"unknown").unwrap(),
        }
        for result in [true, false] {
            assert!(reconcile(root, Some(&Recovery(Some(result)))).is_err());
            assert!(pending(root).unwrap());
            assert!(!root.join("A/ONE").exists());
            assert!(stage.join("A/ONE").is_file());
        }
    }
}
