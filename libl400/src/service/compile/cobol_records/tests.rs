//! Pure constructor preflight and own artifact compilation. Never calls Toolchain
//! run/execute, publication, serve_connection, installed CALL or history code.
use super::*;
use crate::service::PeerCredentials;
use std::{
    fs,
    path::PathBuf,
    sync::{Arc, atomic::AtomicBool},
};
const SOURCE: &str =
    include_str!("../../../../../cob400_compiler/tests/record_programs/scansql.cob");
const CONFIG: &str =
    include_str!("../../../../../cob400_compiler/tests/record_programs/scansql.json");
#[cfg(feature = "native-cobol-record-tests")]
mod entry;
struct Fixture {
    session: Session,
    root: tempfile::TempDir,
}
impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        crate::bootstrap_l400_root(root.path()).unwrap();
        crate::service::private_directory(&root.path().join(".jobs")).unwrap();
        let session = Self::session(root.path());
        crate::context::with_context(&session.context, || {
            let lib = root.path().join("APP");
            fs::create_dir(&lib).unwrap();
            crate::catalog_object(&lib, "*LIB", Some("LIB"), None).unwrap();
            let src = lib.join("SRC");
            fs::create_dir(&src).unwrap();
            crate::catalog_object(&src, "*FILE", Some("SRC"), None).unwrap();
            fs::write(src.join("SCANSQL"), SOURCE).unwrap();
            fs::write(src.join("SETUP"), CONFIG).unwrap();
        });
        Self { session, root }
    }
    fn session(root: &std::path::Path) -> Session {
        // The real CURRENT process account, resolved by the existing constructor.
        // No fabricated UID/profile, login, socket, peer-auth or privilege claim.
        Session::create(
            root,
            PeerCredentials {
                pid: std::process::id() as i32,
                uid: unsafe { libc::geteuid() },
                gid: unsafe { libc::getegid() },
            },
            None,
        )
        .unwrap()
    }
    fn member(&self, name: &str) -> PathBuf {
        self.root.path().join("APP/SRC").join(name)
    }
    fn fields() -> BTreeMap<String, String> {
        BTreeMap::from([
            ("MODULE".into(), "APP/SCANSQL".into()),
            ("SRCFILE".into(), "APP/SRC".into()),
            ("SRCMBR".into(), "SCANSQL".into()),
            ("RCDSRCFILE".into(), "APP/SRC".into()),
            ("RCDSRCMBR".into(), "SETUP".into()),
        ])
    }
    fn capture(&self, f: &BTreeMap<String, String>) -> Snapshot {
        let main = source::read_for_compilation(&f["SRCFILE"], &f["SRCMBR"]).unwrap();
        read(&self.session, f, "CRTCBLMOD", &main).unwrap().unwrap()
    }
}
#[test]
fn constructor_options_reject_ambiguous_profiles_without_changing_legacy() {
    assert!(selection(&BTreeMap::new(), "CRTCBLMOD").unwrap().is_none());
    let f = Fixture::fields();
    assert!(selection(&f, "CRTCBLMOD").unwrap().is_some());
    for cmd in ["CRTCBLPGM", "CRTRPGPGM", "CRTPGM", "CRTCLMOD"] {
        assert!(selection(&f, cmd).is_err(), "{cmd}");
    }
    for (k, v) in [
        ("SRCFILE", "SRC"),
        ("SRCMBR", "*FIRST"),
        ("RCDSRCFILE", "../SRC"),
        ("RCDSRCMBR", "A/B"),
        ("SQLPREFIX", "CSQL"),
        ("SRCFMT", "*FIXED"),
        ("INCSRCFILE", "APP/SRC"),
        ("ENTRY", "MAIN"),
        ("PGM", "APP/P"),
    ] {
        let mut x = f.clone();
        x.insert(k.into(), v.into());
        assert!(selection(&x, "CRTCBLMOD").is_err(), "{k}");
    }
    for k in ["SRCFILE", "SRCMBR", "RCDSRCFILE", "RCDSRCMBR"] {
        let mut x = f.clone();
        x.remove(k);
        assert!(selection(&x, "CRTCBLMOD").is_err(), "{k}");
    }
    assert!(revalidate(&Fixture::new().session, &BTreeMap::new(), "CRTRPGPGM", None).is_ok());
}
#[test]
fn actual_account_snapshot_preserves_complete_origin_contract_and_legacy_boundary() {
    let t = Fixture::new();
    crate::context::with_context(&t.session.context, || {
        let f = Fixture::fields();
        let s = t.capture(&f);
        assert_eq!(s.owner.identity, t.session.context.identity);
        assert_eq!(s.owner.job, t.session.job_id);
        assert_eq!(s.main.source.reference, "APP/SRC(SCANSQL)");
        assert_eq!(s.config.source.reference, "APP/SRC(SETUP)");
        assert_eq!(s.entry, "SCANSQL");
        assert_eq!(
            serde_json::from_slice::<Config>(s.bytes()).unwrap().version,
            "COBRECSQL1"
        );
        let p = Program::compile(SOURCE, Config::decode(s.bytes()).unwrap()).unwrap();
        assert_eq!(s.contract_sha256, crate::spool::digest(p.contract()));
        revalidate(&t.session, &f, "CRTCBLMOD", Some(&s)).unwrap();
        let mut missing = None;
        assert!(manifest(Some(&s), &mut missing).is_err());
        let mut m = super::super::inputs::manifest(&s.main.source, &[]).unwrap();
        manifest(Some(&s), &mut m).unwrap();
        let m = m.unwrap();
        for v in [
            &s.main.revision,
            &s.config.revision,
            &s.main.ownership_sha256,
            &s.config.ownership_sha256,
            &s.contract_sha256,
            &crate::spool::digest(s.bytes()),
        ] {
            assert!(m.contains(v));
        }
        assert!(!m.contains(&t.session.job_id));
        assert!(!m.contains(SOURCE));
        assert!(revalidate(&t.session, &f, "CRTCBLMOD", None).is_err());
        let mut absent = f.clone();
        absent.remove("RCDSRCFILE");
        absent.remove("RCDSRCMBR");
        assert!(revalidate(&t.session, &absent, "CRTCBLMOD", Some(&s)).is_err());
        assert!(revalidate(&t.session, &f, "CRTCBLPGM", Some(&s)).is_err());
    });
}
#[test]
fn snapshot_is_session_owned_requires_current_context_and_honors_cooperative_cancel() {
    let t = Fixture::new();
    let f = Fixture::fields();
    let s = crate::context::with_context(&t.session.context, || t.capture(&f));
    assert!(revalidate(&t.session, &f, "CRTCBLMOD", Some(&s)).is_err());
    let other = Fixture::session(t.root.path());
    crate::context::with_context(&other.context, || {
        assert!(revalidate(&t.session, &f, "CRTCBLMOD", Some(&s)).is_err());
        assert!(revalidate(&other, &f, "CRTCBLMOD", Some(&s)).is_err());
    });
    crate::context::with_context(&t.session.context, || {
        crate::cancellation::scope(Arc::new(AtomicBool::new(true)), || {
            assert!(revalidate(&t.session, &f, "CRTCBLMOD", Some(&s)).is_err());
            let main = s.main.source.clone();
            assert!(read(&t.session, &f, "CRTCBLMOD", &main).is_err());
        });
        revalidate(&t.session, &f, "CRTCBLMOD", Some(&s)).unwrap();
    });
}
#[test]
fn replaced_source_or_config_with_identical_bytes_is_stale() {
    for name in ["SCANSQL", "SETUP"] {
        let t = Fixture::new();
        crate::context::with_context(&t.session.context, || {
            let f = Fixture::fields();
            let s = t.capture(&f);
            let path = t.member(name);
            let replacement = t.member("REPLACEMENT");
            fs::write(&replacement, fs::read(&path).unwrap()).unwrap();
            fs::rename(replacement, path).unwrap();
            assert!(
                revalidate(&t.session, &f, "CRTCBLMOD", Some(&s)).is_err(),
                "{name}"
            );
        });
    }
}
#[test]
fn malformed_changed_source_or_config_cannot_be_published_as_previous_snapshot() {
    for (name, body) in [
        ("SCANSQL", SOURCE.replace("SCANSQL", "RENAMED")),
        ("SETUP", CONFIG.replace("COMBSCAN", "OTHER")),
        ("SETUP", CONFIG.replace("COBRECSQL1", "COBREC1")),
        ("SETUP", "{broken".into()),
    ] {
        let t = Fixture::new();
        crate::context::with_context(&t.session.context, || {
            let f = Fixture::fields();
            let s = t.capture(&f);
            fs::write(t.member(name), body).unwrap();
            assert!(revalidate(&t.session, &f, "CRTCBLMOD", Some(&s)).is_err());
        });
    }
}
#[test]
fn stale_origin_or_missing_ownership_metadata_is_rejected_without_inventing_permissions() {
    let t = Fixture::new();
    crate::context::with_context(&t.session.context, || {
        let f = Fixture::fields();
        let s = t.capture(&f);
        fs::write(t.member("OTHER"), CONFIG).unwrap();
        let mut changed = f.clone();
        changed.insert("RCDSRCMBR".into(), "OTHER".into());
        assert!(revalidate(&t.session, &changed, "CRTCBLMOD", Some(&s)).is_err());
        xattr::remove(
            t.root.path().join("APP/SRC"),
            crate::object::L400_OWNER_UID_ATTR,
        )
        .unwrap();
        assert!(revalidate(&t.session, &f, "CRTCBLMOD", Some(&s)).is_err());
        // Actual owner has All under current policy. This is missing provenance,
        // NOT a claim to qualify revocation by another UID or change authority.
    });
}
#[test]
fn compiler_catalog_is_rechecked_and_client_data_cannot_replace_current_definition() {
    let t = Fixture::new();
    crate::context::with_context(&t.session.context, || {
        let f = Fixture::fields();
        let s = t.capture(&f);
        xattr::set(
            t.root.path().join("QSYS/CRTCBLMOD"),
            "user.l400.cmd.params",
            b"obsolete",
        )
        .unwrap();
        assert!(revalidate(&t.session, &f, "CRTCBLMOD", Some(&s)).is_err());
    });
}
#[cfg(feature = "native-cobol-record-tests")]
#[test]
fn pinned_cataloged_sources_produce_real_context2_module_and_fail_closed_descriptor() {
    let compiler = std::env::var_os("L400_COB400C").expect("qualified existing cob400c required");
    let t = Fixture::new();
    crate::context::with_context(&t.session.context, || {
        let f = Fixture::fields();
        let s = t.capture(&f);
        let work = tempfile::tempdir().unwrap();
        fs::write(work.path().join("source.cob"), &s.main.source.content).unwrap();
        fs::write(work.path().join("records.json"), s.bytes()).unwrap();
        // Same artifact-only producer/options used by the existing constructor.
        // No Toolchain::run (process management/publication), no body invocation.
        let output = std::process::Command::new(compiler)
            .current_dir(work.path())
            .env(crate::compiler::ARTIFACT_ONLY_ENV, "1")
            .args([
                "--module",
                "--input",
                "source.cob",
                "--output",
                "module.o",
                "--record-config",
                "records.json",
                "--source-format",
                "free",
            ])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let bytes = crate::compiler::read_native_module(&work.path().join("module.o")).unwrap();
        revalidate(&t.session, &f, "CRTCBLMOD", Some(&s)).unwrap();
        let mut m = super::super::inputs::manifest(&s.main.source, &[]).unwrap();
        manifest(Some(&s), &mut m).unwrap();
        let descriptor = format!(
            "manifest_version=1\ntoolchain=cob400c\ntoolchain_version={}\nsize={}\nchecksum={}\nsource={}\nmodule_origin=CRTCBLMOD\nmodule_abi=gnucobol-native\nmodule_format=*FREE\n{}",
            env!("CARGO_PKG_VERSION"),
            bytes.len(),
            crate::spool::digest(&bytes),
            s.main.source.reference,
            m.unwrap()
        );
        let parse = |text: &str| super::super::modules::cobol::parse(text, bytes.len());
        let parsed = parse(&descriptor).unwrap();
        assert_eq!(parsed.context2.as_ref().unwrap().entry, "SCANSQL");
        assert_eq!(
            parsed.context2.as_ref().unwrap().contract_sha256,
            s.contract_sha256
        );
        assert!(parsed.sql_prefix.is_none());
        assert!(parsed.static_program_binding().is_err());
        for (from, to) in [
            ("module_context_abi=2", "module_context_abi=1"),
            (
                "module_context_profile=COBRECSQL1",
                "module_context_profile=COBREC1",
            ),
            (
                "module_context_entry=SCANSQL",
                "module_context_entry=invalid",
            ),
            ("module_format=*FREE", "module_format=*FIXED"),
            (
                "module_context_config_source=APP/SRC(SETUP)",
                "module_context_config_source=APP/SRC(SCANSQL)",
            ),
            ("input_count=1", "input_count=2"),
        ] {
            assert!(parse(&descriptor.replace(from, to)).is_err(), "{from}");
        }
        for key in [
            "module_context_program_revision",
            "module_context_program_owner_sha256",
            "module_context_config_source",
            "module_context_config_file_id",
            "module_context_config_source_sha256",
            "module_context_config_revision",
            "module_context_config_owner_sha256",
            "module_context_config_sha256",
            "module_context_contract_sha256",
        ] {
            let missing = descriptor
                .lines()
                .filter(|l| !l.starts_with(&format!("{key}=")))
                .collect::<Vec<_>>()
                .join("\n");
            assert!(parse(&missing).is_err(), "{key}");
        }
        assert!(
            parse(&(descriptor.clone() + "module_sql_profile=COBSQL2\nmodule_sql_prefix=CSQL\n"))
                .is_err()
        );
        assert!(parse(&(descriptor.clone() + "approved=true\n")).is_err());
        let evidence = serde_json::json!({"source":"APP/SRC(SCANSQL)","config":"APP/SRC(SETUP)","entry":s.entry,"module_bytes":bytes.len(),"module_sha256":crate::spool::digest(&bytes),"contract_sha256":s.contract_sha256,"config_sha256":crate::spool::digest(s.bytes()),"descriptor_sha256":parsed.manifest_sha256,"body_invoked":false,"installed_worker_executed":false,"admission_created":false});
        if let Some(dir) = std::env::var_os("L400_NATIVE_EVIDENCE_DIR") {
            fs::write(
                std::path::Path::new(&dir).join("context2-native-module.json"),
                serde_json::to_vec_pretty(&evidence).unwrap(),
            )
            .unwrap();
        }
    });
}
