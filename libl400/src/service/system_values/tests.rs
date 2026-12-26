use super::*;
use crate::service::{PROTOCOL_VERSION, PeerCredentials, execute_request, private_directory};
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    sync::RwLock,
};

fn open(root: &Path) -> Session {
    let peer = PeerCredentials {
        pid: std::process::id() as i32,
        uid: unsafe { libc::geteuid() },
        gid: unsafe { libc::getegid() },
    };
    Session::create(root, peer, None).unwrap()
}

fn fixture() -> (tempfile::TempDir, Session) {
    let root = tempfile::tempdir().unwrap();
    crate::bootstrap_l400_root(root.path()).unwrap();
    private_directory(&root.path().join(".jobs")).unwrap();
    super::super::filesystem::recover(root.path()).unwrap();
    let session = open(root.path());
    (root, session)
}

fn run(session: &mut Session, args: &str) -> Response {
    execute_request(
        session,
        Request {
            version: PROTOCOL_VERSION,
            command: if args.is_empty() {
                "WRKSYSVAL"
            } else {
                "CHGSYSVAL"
            }
            .into(),
            arguments: args.split_whitespace().map(str::to_string).collect(),
            structured: true,
        },
        &RwLock::new(()),
        None,
    )
}

#[test]
fn display_requires_no_mutation_and_old_revisions_cannot_overwrite() {
    let (root, mut one) = fixture();
    let file = root.path().join(FILE);
    let view = run(&mut one, "");
    assert_eq!(view.code, "CPF0000", "{}", view.message);
    assert_eq!(view.tables[0].rows[0][1].as_deref(), Some("L400"));
    assert_eq!(view.tables[0].rows[0][2].as_deref(), Some("*YES"));
    assert!(!file.exists());
    let mut two = open(root.path());
    let update = run(&mut two, "SYSVAL(QDATEFMT) VALUE(DMY) REVISION(0)");
    assert_eq!(update.code, "CPF0000", "{}", update.message);
    assert_eq!(fs::metadata(&file).unwrap().mode() & 0o7777, 0o600);
    let saved = fs::read(&file).unwrap();
    let stale = run(&mut one, "SYSVAL(QDATEFMT) VALUE(MDY) REVISION(0)");
    assert_eq!(stale.code, "CPF0001");
    assert!(stale.message.contains("Refresh WRKSYSVAL"));
    assert_eq!(fs::read(&file).unwrap(), saved);
    let mut fresh = open(root.path());
    let read = run(&mut fresh, "");
    assert_eq!(read.tables[0].rows[1][1].as_deref(), Some("DMY"));
    assert!(
        read.tables[0]
            .rows
            .iter()
            .all(|r| r[4].as_deref() == Some("1"))
    );
    assert_eq!(
        run(&mut fresh, "SYSVAL(QTIMZON) VALUE(-0300) REVISION(1)").code,
        "CPF0000"
    );
    assert_eq!(
        run(&mut fresh, "SYSVAL(QSYSNAME) VALUE(SYSTEM7) REVISION(2)").code,
        "CPF0000"
    );
    assert_eq!(
        run(&mut fresh, "SYSVAL(QSTGLOWLMT) VALUE(5) REVISION(3)").code,
        "CPF0000"
    );
    assert_eq!(status(root.path()).unwrap()[0].1, "SYSTEM7");
    assert!(status(root.path()).unwrap()[1].1.ends_with("-0300"));
}

#[test]
fn reject_corrupt_content_links_and_lax_permissions_without_repair() {
    let (root, mut session) = fixture();
    let path = root.path().join(FILE);
    let target = root.path().join("unrelated");
    fs::write(&target, b"keep").unwrap();
    symlink(&target, &path).unwrap();
    let args = "SYSVAL(QDATEFMT) VALUE(DMY) REVISION(0)";
    assert_ne!(run(&mut session, args).code, "CPF0000");
    assert_eq!(fs::read(&target).unwrap(), b"keep");
    fs::remove_file(&path).unwrap();
    for data in [
        b"{}".to_vec(),
        vec![b' '; LIMIT as usize + 1],
        br#"{"format":99}"#.to_vec(),
    ] {
        fs::write(&path, &data).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(run(&mut session, "").tables.is_empty());
        assert_ne!(run(&mut session, args).code, "CPF0000");
        assert_eq!(fs::read(&path).unwrap(), data);
    }
    fs::remove_file(&path).unwrap();
    assert_eq!(run(&mut session, args).code, "CPF0000");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    assert_ne!(run(&mut session, "").code, "CPF0000");
}

#[test]
fn interrupted_publication_requires_reread_instead_of_automatic_retry() {
    let (root, mut session) = fixture();
    let _failure = persistence::fail_after_rename_once(&root.path().join(FILE));
    let arg = "SYSVAL(QSYSNAME) VALUE(TEST) REVISION(0)";
    let result = run(&mut session, arg);
    assert_ne!(result.code, "CPF0000");
    assert!(result.message.contains("Refresh WRKSYSVAL"));
    assert_ne!(run(&mut session, arg).code, "CPF0000");
    let content = Values::read(root.path()).unwrap();
    assert_eq!(content.name, "TEST");
    assert_eq!(content.revision, 1);
}

#[test]
fn invalid_fields_nested_calls_and_stale_commands_cannot_publish() {
    let (root, mut session) = fixture();
    for bad in [
        "SYSVAL(QKRNGRD) VALUE(*YES) REVISION(0)",
        "SYSVAL(QSYSNAME) VALUE(1TEST) REVISION(0)",
        "SYSVAL(QDATEFMT) VALUE(UNKNOWN) REVISION(0)",
        "SYSVAL(QTIMZON) VALUE(+1260) REVISION(0)",
        "SYSVAL(QSTGLOWLMT) VALUE(55) REVISION(0)",
        "SYSVAL(QSYSNAME) VALUE(A) VALUE(B) REVISION(0)",
        "SYSVAL(QSYSNAME) VALUE(A) REVISION(0) EXTRA(YES)",
        "SYSVAL(QSYSNAME) VALUE(A)",
    ] {
        assert_ne!(run(&mut session, bad).code, "CPF0000", "{bad}");
    }
    let valid = "SYSVAL(QDATEFMT) VALUE(DMY) REVISION(0)";
    session.call_depth = 1;
    assert_ne!(run(&mut session, valid).code, "CPF0000");
    session.call_depth = 0;
    xattr::set(
        root.path().join("QSYS/CHGSYSVAL"),
        "user.l400.cmd.schema",
        b"0",
    )
    .unwrap();
    assert_ne!(run(&mut session, valid).code, "CPF0000");
    assert_eq!(
        run(&mut session, "").tables[0].rows[0][2].as_deref(),
        Some("*NO")
    );
    assert!(!root.path().join(FILE).exists());
}

#[test]
fn operator_offset_rolls_the_local_date_without_mutating_utc() {
    let mut value = Values {
        zone: "-0300".into(),
        ..Values::default()
    };
    assert_eq!(
        value.clock(0).unwrap(),
        ("1969-12-31".into(), "21:00:00".into())
    );
    value.date = "DMY".into();
    assert_eq!(value.clock(0).unwrap().0, "31/12/1969");
    value.date = "MDY".into();
    assert_eq!(value.clock(0).unwrap().0, "12/31/1969");
    assert_eq!(offset("+1400").unwrap(), 50400);
    assert_eq!(offset("-1200").unwrap(), -43200);
    for invalid in [
        "", "+1401", "-1201", "+1:30", "-2360", "-001a", "-00000", "UTC+1",
    ] {
        assert!(offset(invalid).is_err());
    }
}
