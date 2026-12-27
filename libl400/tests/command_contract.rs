use std::process::{Command, Output};
use tempfile::TempDir;

struct System {
    root: TempDir,
    run: TempDir,
}

impl System {
    fn new() -> Self {
        Self {
            root: tempfile::tempdir().unwrap(),
            run: tempfile::tempdir().unwrap(),
        }
    }

    fn command(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_l400cmd"))
            .args(args)
            .env("L400_ROOT", self.root.path())
            .env("L400_RUN_DIR", self.run.path())
            .env_remove("L400_USER")
            .env_remove("L400_GROUPS")
            .env_remove("L400_JOB_ID")
            .env_remove("L400_SESSION_ID")
            .env_remove("L400_CURLIB")
            .env_remove("L400_LIBLIST")
            .output()
            .unwrap()
    }
}

#[test]
fn malformed_or_duplicate_parameters_do_not_create_objects() {
    let system = System::new();
    for args in [
        vec!["CRTLIB", "LIB(BAD))"],
        vec!["CRTLIB", "LIB(BAD)", "lib(OTHER)"],
        vec!["CRTLIB", "LIB(BAD)", "TEXT('unterminated)"],
        vec!["CRTLIB", "LIB(BAD)EXTRA(X)"],
        vec!["CRTLIB", "LIB(BAD)", "BOGUS(1)"],
    ] {
        let output = system.command(&args);
        assert!(!output.status.success(), "{args:?}");
        assert!(!system.root.path().join("BAD").exists());
        assert!(!system.root.path().join("OTHER").exists());
    }
}

#[test]
fn text_is_preserved_and_cannot_inject_internal_keyword_fields() {
    let system = System::new();
    let output = system.command(&["CRTLIB", "LIB(SALES)", "TEXT('O''Brien LIB=OTHER (á)')"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert!(!system.root.path().join("OTHER").exists());
    let description = l400::describe_object(&system.root.path().join("SALES")).unwrap();
    assert_eq!(description.text.as_deref(), Some("O'Brien LIB=OTHER (á)"));
}

#[test]
fn runtime_failure_has_a_failing_process_exit_status() {
    let system = System::new();
    let output = system.command(&["DSPOBJD", "OBJ(QGPL/MISSING)"]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("CPF"));
}

#[test]
fn grant_check_display_and_revoke_use_the_real_command_path() {
    let system = System::new();
    let library = l400::object::create_library(system.root.path(), "QGPL").unwrap();
    let object =
        l400::object::create_object_with_metadata(&library, "DATA", "*DTAQ", None, None).unwrap();
    for args in [
        vec![
            "GRTOBJAUT",
            "OBJ(QGPL/DATA)",
            "USER(*PUBLIC)",
            "AUT(*EXCLUDE)",
        ],
        vec![
            "GRTOBJAUT",
            "OBJ(QGPL/DATA)",
            "USER(APPLICATION)",
            "AUT(*CHANGE)",
        ],
        vec![
            "CHKOBJAUT",
            "OBJ(QGPL/DATA)",
            "USER(APPLICATION)",
            "AUT(*USE)",
        ],
    ] {
        let output = system.command(&args);
        assert!(
            output.status.success(),
            "{args:?}: {} {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let output = system.command(&["DSPOBJAUT", "OBJ(QGPL/DATA)"]);
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("APPLICATION"));
    assert!(
        !system
            .command(&[
                "CHKOBJAUT",
                "OBJ(QGPL/DATA)",
                "USER(APPLICATION)",
                "AUT(*ALL)"
            ])
            .status
            .success()
    );
    assert!(
        system
            .command(&["RVKOBJAUT", "OBJ(QGPL/DATA)", "USER(APPLICATION)"])
            .status
            .success()
    );
    assert!(
        !system
            .command(&["CHKOBJAUT", "OBJ(QGPL/DATA)", "USER(APPLICATION)"])
            .status
            .success()
    );
    assert!(
        !l400::auth::get_object_authorities(&object)
            .unwrap()
            .contains_key("APPLICATION")
    );
}

#[test]
fn environment_cannot_impersonate_an_authorized_profile_or_group() {
    use l400::auth::{L400Authority, grant_object_authority};
    let system = System::new();
    let library = l400::object::create_library(system.root.path(), "QGPL").unwrap();
    let object =
        l400::object::create_object_with_metadata(&library, "DATA", "*DTAQ", None, None).unwrap();
    xattr::set(&object, l400::object::L400_OWNER_ATTR, b"PRIVILEGED").unwrap();
    grant_object_authority(&object, "*PUBLIC", L400Authority::Exclude).unwrap();
    grant_object_authority(&object, "PRIVILEGED", L400Authority::All).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_l400cmd"))
        .args(["DSPOBJD", "OBJ(QGPL/DATA)"])
        .env("L400_ROOT", system.root.path())
        .env("L400_RUN_DIR", system.run.path())
        .env("L400_USER", "PRIVILEGED")
        .env("L400_GROUPS", "PRIVILEGED")
        .env("USER", "PRIVILEGED")
        .env("SUDO_USER", "PRIVILEGED")
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("CPF2204"));
}

#[test]
fn authority_denials_report_the_required_right_without_echoing_the_caller() {
    use l400::auth::{L400Authority, set_object_authorities};
    let system = System::new();
    let library = l400::object::create_library(system.root.path(), "QGPL").unwrap();
    let queue = l400::object::create_object(&library, "PRINT", "*OUTQ").unwrap();
    for path in [&library, &queue] {
        xattr::set(path, l400::object::L400_OWNER_ATTR, b"OTHEROWNER").unwrap();
        set_object_authorities(
            path,
            &[("*PUBLIC".to_owned(), L400Authority::Exclude)].into(),
        )
        .unwrap();
    }

    for (args, target, required) in [
        (
            vec!["CRTOUTQ", "OUTQ(QGPL/NEWQ)"],
            &library,
            "*CHANGE authority on the library",
        ),
        (
            vec!["CRTCMD", "CMD(QGPL/NEWCMD)"],
            &library,
            "*CHANGE authority on the library",
        ),
        (
            vec!["DLTOUTQ", "OUTQ(QGPL/PRINT)", "CONFIRM(*YES)"],
            &queue,
            "*ALL authority on the output queue",
        ),
    ] {
        let output = system.command(&args);
        assert!(!output.status.success());
        let expected = format!(
            "CPF2204 SEV(40) Authority insufficient OBJ({}) - {} requires {required}\n",
            target.display(),
            args[0]
        );
        // Check the complete diagnostic without printing a potentially sensitive failure.
        assert!(
            output.stdout == expected.as_bytes(),
            "Unexpected {} output",
            args[0]
        );
        assert!(output.stderr.is_empty());
    }
    assert!(!library.join("NEWQ").exists());
    assert!(!library.join("NEWCMD").exists());
    assert!(queue.exists());
}

#[test]
fn data_commands_execute_across_processes_and_preserve_members() {
    let system = System::new();
    for args in [
        vec!["CRTLIB", "LIB(QDATA)"],
        vec!["CRTPF", "FILE(QDATA/ORDERS)", "RCDLEN(80)"],
        vec!["CRTLF", "FILE(QDATA/BYNAME)", "SRCFILE(QDATA/ORDERS)"],
        vec![
            "WRTPFM",
            "FILE(QDATA/ORDERS)",
            "KEY(A)",
            "DATA(First member)",
        ],
        vec!["ADDPFM", "FILE(QDATA/ORDERS)", "MBR(SECOND)"],
        vec![
            "WRTPFM",
            "FILE(QDATA/ORDERS)",
            "MBR(SECOND)",
            "KEY(A)",
            "DATA(Second member)",
        ],
        vec!["CRTDTAQ", "DTAQ(QDATA/NOTIFY)"],
        vec!["SNDDTAQ", "DTAQ(QDATA/NOTIFY)", "MSG('O''Brien DATA=kept')"],
    ] {
        let output = system.command(&args);
        assert!(
            output.status.success(),
            "{args:?}: {} {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let output = system.command(&["DSPPFM", "FILE(QDATA/ORDERS)"]);
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success());
    assert!(text.contains("First member"));
    assert!(!text.contains("Second member"));
    let output = system.command(&["DSPPFM", "FILE(QDATA/ORDERS)", "MBR(MISSING)"]);
    assert!(!output.status.success());
    let path = system.root.path().join("QDATA/ORDERS");
    assert!(
        !l400::db::list_pf_members(&path)
            .unwrap()
            .contains(&"MISSING".into())
    );
    let received = system.command(&["RCVDTAQ", "DTAQ(QDATA/NOTIFY)", "WAIT(0)"]);
    assert!(received.status.success());
    assert!(String::from_utf8_lossy(&received.stdout).contains("O'Brien DATA=kept"));
    assert!(
        !system
            .command(&["RCVDTAQ", "DTAQ(QDATA/NOTIFY)"])
            .status
            .success()
    );
    assert!(
        !system
            .command(&["CLRPFM", "FILE(QDATA/ORDERS)"])
            .status
            .success()
    );
    assert!(
        system
            .command(&["CLRPFM", "FILE(QDATA/ORDERS)", "CONFIRM(*YES)"])
            .status
            .success()
    );
    let second = system.command(&["DSPPFM", "FILE(QDATA/ORDERS)", "MBR(SECOND)"]);
    assert!(String::from_utf8_lossy(&second.stdout).contains("Second member"));
}

#[test]
fn invalid_data_definitions_do_not_create_objects_and_sql_obeys_authority() {
    let system = System::new();
    assert!(system.command(&["CRTLIB", "LIB(QDATA)"]).status.success());
    for parameter in [
        "RCDLEN(0)",
        "RCDLEN(x)",
        "FIELDS(OTHER:CHAR:4)",
        "FIELDS(KEY:CHAR:999)",
        "FIELDS(KEY:CHAR:4,KEY:CHAR:4)",
    ] {
        assert!(
            !system
                .command(&["CRTPF", "FILE(QDATA/BAD)", parameter])
                .status
                .success()
        );
        assert!(!system.root.path().join("QDATA/BAD").exists());
    }
    assert!(
        system
            .command(&["CRTPF", "FILE(QDATA/PRIVATE)"])
            .status
            .success()
    );
    let current = l400::identity::current_profile();
    let user_param = format!("USER({current})");
    assert!(
        system
            .command(&[
                "GRTOBJAUT",
                "OBJ(QDATA/PRIVATE)",
                &user_param,
                "AUT(*EXCLUDE)"
            ])
            .status
            .success()
    );
    // This fixture evaluates a private grant after ownership is transferred.
    xattr::set(
        system.root.path().join("QDATA/PRIVATE"),
        l400::object::L400_OWNER_ATTR,
        b"OTHEROWNER",
    )
    .unwrap();
    for args in [
        vec!["DSPPFM", "FILE(QDATA/PRIVATE)"],
        vec!["WRTPFM", "FILE(QDATA/PRIVATE)", "KEY(A)", "DATA(denied)"],
        vec!["STRSQL", "SELECT KEY, DATA FROM QDATA/PRIVATE"],
        vec![
            "STRSQL",
            "INSERT INTO QDATA/PRIVATE (KEY, DATA) VALUES ('A', 'denied')",
        ],
    ] {
        assert!(!system.command(&args).status.success(), "{args:?}");
    }
}

#[test]
fn batch_submission_cannot_claim_another_user() {
    let system = System::new();
    let output = Command::new(env!("CARGO_BIN_EXE_sbmjob"))
        .args(["--user", "UNAUTHORIZED", "/bin/true"])
        .env("L400_ROOT", system.root.path())
        .env("L400_RUN_DIR", system.run.path())
        .env("USER", "UNAUTHORIZED")
        .env("SUDO_USER", "UNAUTHORIZED")
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("CPF2204"));
    assert_eq!(std::fs::read_dir(system.run.path()).unwrap().count(), 0);
}
