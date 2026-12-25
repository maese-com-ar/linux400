use std::{
    fs,
    os::unix::fs::PermissionsExt,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

fn private_root() -> tempfile::TempDir {
    tempfile::Builder::new()
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir()
        .unwrap()
}
fn loader(root: &std::path::Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_l400-loader"));
    cmd.env("L400_RUN_DIR", root)
        .env("L400_BPF_PATH", root.join("missing-bpf"));
    cmd
}
struct Guard(Child);
impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
#[test]
fn duplicate_process_preserves_status_and_sigterm_stops_owner() {
    let root = private_root();
    let mut child = Guard(
        loader(root.path())
            .args(["--mode", "dev"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let status = root.path().join("loader-status");
    let deadline = Instant::now() + Duration::from_secs(5);
    let original = loop {
        if let Ok(text) = fs::read_to_string(&status)
            && text.contains("phase=fallback\n")
        {
            break text;
        }
        assert!(Instant::now() < deadline, "loader did not reach fallback");
        assert!(child.0.try_wait().unwrap().is_none(), "loader exited early");
        std::thread::sleep(Duration::from_millis(10));
    };
    let second = loader(root.path())
        .args(["--mode", "dev", "--once"])
        .output()
        .unwrap();
    assert!(!second.status.success());
    assert_eq!(fs::read_to_string(&status).unwrap(), original);
    assert_eq!(unsafe { libc::kill(child.0.id() as i32, libc::SIGTERM) }, 0);
    assert!(child.0.wait().unwrap().success());
    assert_eq!(
        fs::metadata(&status).unwrap().permissions().mode() & 0o777,
        0o644
    );
    let read = loader(root.path()).arg("--status").output().unwrap();
    assert!(read.status.success());
    let stdout = String::from_utf8(read.stdout).unwrap();
    assert!(stdout.contains("phase=stopped\n") && stdout.contains("protection_active=0\n"));
}
#[test]
fn status_is_read_only_and_rejects_unwitnessed_active_report() {
    let root = private_root();
    assert!(
        !loader(root.path())
            .arg("--status")
            .output()
            .unwrap()
            .status
            .success()
    );
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
    let stale =
        "mode=full\nphase=active\nprotection_active=1\neffective_mode=full\nknown_gaps=none\n";
    let path = root.path().join("loader-status");
    fs::write(&path, stale).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    let result = loader(root.path()).arg("--status").output().unwrap();
    assert!(result.status.success());
    let text = String::from_utf8(result.stdout).unwrap();
    assert!(
        text.contains("phase=lost\n")
            && text.contains("protection_active=0\n")
            && text.contains("effective_mode=degraded\n")
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), stale);
}

#[test]
fn fallback_reports_xattrs_for_the_selected_catalog_and_preserves_its_files() {
    let root = private_root();
    let catalog = root.path().join("catalog");
    fs::create_dir(&catalog).unwrap();
    let existing = catalog.join(".xattr_test");
    fs::write(&existing, b"keep").unwrap();
    xattr::set(&existing, "user.l400_test", b"original").unwrap();
    let run_dir = root.path().join("run");
    let output = loader(&run_dir)
        .args(["--mode", "dev", "--once", "--catalog-root"])
        .arg(&catalog)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let status = fs::read_to_string(run_dir.join("loader-status")).unwrap();
    assert!(status.contains("xattrs_supported=1\n"), "{status}");
    assert!(status.contains("protection_active=0\n"), "{status}");
    assert_eq!(fs::read(&existing).unwrap(), b"keep");
    assert_eq!(
        xattr::get(&existing, "user.l400_test").unwrap().unwrap(),
        b"original"
    );
    assert_eq!(fs::read_dir(&catalog).unwrap().count(), 1);

    let missing = root.path().join("missing-catalog");
    let missing_run = root.path().join("missing-run");
    let output = loader(&missing_run)
        .args(["--mode", "dev", "--once", "--catalog-root"])
        .arg(&missing)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let status = fs::read_to_string(missing_run.join("loader-status")).unwrap();
    assert!(status.contains("xattrs_supported=0\n"), "{status}");
    assert!(!missing.exists());
}
