//! Generated mains compile/link only; producer/context/transport executed in process.
use super::*;
use crate::report_spool::program::{Config, Transport, run_with_transport};
struct Commands<'a> {
    fixture: &'a Fixture,
    calls: Vec<String>,
}
impl Transport for Commands<'_> {
    fn command(&mut self, name: &str, args: &[String]) -> io::Result<Response> {
        self.calls.push(name.into());
        self.fixture.manager.execute(
            &self.fixture.session,
            name,
            &args.join(" "),
            &self.fixture.catalog,
            None,
        )
    }
}
fn run_program(cobol: bool) {
    let input = crate::report_spool::tests::fixture();
    let f = fixture();
    let printer = catalog_printer(&f, &input.file);
    let config = Config::new(
        printer.model(),
        &input.plan,
        if cobol {
            "prtf_cob_fixture"
        } else {
            "prtf_c_fixture"
        },
        "QGPL/REPORTQ",
        "ORDERPRT",
    )
    .unwrap();
    let out = tempfile::tempdir_in(std::env::var_os("L400_NATIVE_BUILD_DIR").unwrap())
        .unwrap()
        .keep();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let source = root.join(if cobol {
        "src/service/spool/language_fixtures/producer.cob"
    } else {
        "src/service/spool/language_fixtures/producer.c"
    });
    let runtime = PathBuf::from(std::env::var_os("L400_PRTF_RUNTIME_LIB").unwrap());
    let elf = crate::compiler::prtf::compile(&config, &source, &out, &runtime, cobol).unwrap();
    assert!(crate::compiler::native_elf(
        &std::fs::read(&elf).unwrap(),
        crate::compiler::NativeArtifact::Program
    ));
    let symbols = Command::new("nm")
        .args(["--defined-only", "--extern-only", "--format=posix"])
        .arg(&elf)
        .output()
        .unwrap();
    assert!(symbols.status.success());
    let symbols = String::from_utf8(symbols.stdout).unwrap();
    for name in ["main", "l400_prtf_program_run_v1", config.entry.as_str()] {
        assert!(
            symbols
                .lines()
                .any(|l| l.split_whitespace().next() == Some(name)),
            "missing {name}"
        );
    }
    // Link precisely the producer object compiled alongside the generated main.
    // The main ELF is NEVER executed. Only the ordinary producer function is loaded.
    let library = out.join("producer.so");
    let mut cc = Command::new("cc");
    cc.args(["-shared", "-o"])
        .arg(&library)
        .arg(out.join("report-program/producer.o"))
        .arg(Path::new(env!("OUT_DIR")).join("libl400_prtf_records.a"));
    if cobol {
        cc.arg("-L")
            .arg(std::env::var_os("L400_COBOL_LIBDIR").unwrap())
            .arg("-lcob");
    }
    let linked = cc.output().unwrap();
    assert!(
        linked.status.success(),
        "{}",
        String::from_utf8_lossy(&linked.stderr)
    );
    let mut library = Library::open(&library);
    if cobol {
        library.1 = false;
    }
    let entry: Entry = unsafe { library.symbol(&config.entry) };
    let mut transport = Commands {
        fixture: &f,
        calls: vec![],
    };
    let receipt = run_with_transport(
        &config,
        "compiled-main-fixture",
        &mut transport,
        |context| {
            if cobol {
                let init: unsafe extern "C" fn(i32, *mut *mut std::ffi::c_char) =
                    unsafe { library.symbol("cob_init") };
                unsafe { init(0, std::ptr::null_mut()) };
            }
            let result = unsafe { entry(context) };
            if cobol {
                let tidy: unsafe extern "C" fn() -> i32 = unsafe { library.symbol("cob_tidy") };
                assert_eq!(unsafe { tidy() }, 0);
            }
            result
        },
    )
    .unwrap();
    assert_eq!(transport.calls, ["L400DSPPRT", "L400PRTF"]);
    let view = f
        .manager
        .execute(
            &f.session,
            "DSPSPLF",
            &format!("SPLF({})", receipt.number),
            &f.catalog,
            None,
        )
        .unwrap();
    let text = view.tables[0].rows[0][1].as_deref().unwrap();
    assert!(text.contains("9007199254740992.20"));
    assert_eq!(text.matches('\x0c').count(), 1);
    // Actual frontend path also compiles the profile; resulting main remains unexecuted.
    let config_file = out.join("configuration.json");
    std::fs::write(&config_file, config.encode().unwrap()).unwrap();
    let frontend = std::env::var_os(if cobol {
        "L400_PRTF_COB400C"
    } else {
        "L400_PRTF_C400C"
    })
    .unwrap();
    let front_elf = out.join("frontend-program");
    let front = Command::new(frontend)
        .args(["--input"])
        .arg(&source)
        .arg("--output")
        .arg(&front_elf)
        .arg("--prtf-config")
        .arg(&config_file)
        .env(crate::compiler::ARTIFACT_ONLY_ENV, "1")
        .env("L400_LIB_PATH", runtime.parent().unwrap())
        .output()
        .unwrap();
    assert!(
        front.status.success(),
        "{} {}",
        String::from_utf8_lossy(&front.stdout),
        String::from_utf8_lossy(&front.stderr)
    );
    assert!(crate::compiler::native_elf(
        &std::fs::read(&front_elf).unwrap(),
        crate::compiler::NativeArtifact::Program
    ));
    evidence(
        serde_json::json!({"profile":"PRTFPGM1","language":if cobol{"COBOL"}else{"C"},"generated_main_linked":true,"frontend_compiled":true,"main_ELF_executed":false,"producer_from_same_build_executed_in_process":true,"actual_catalog_spool_handlers":true,"commands":transport.calls,"DSPSPLF_exact_total":"9007199254740992.20","pages":2,"worker_CALL_history":false,"ELF_sha256":spool::digest(&std::fs::read(&elf).unwrap())}),
    );
}
#[test]
fn c_report_configuration_main_frontend_and_borrowed_context_form_one_flow() {
    run_program(false);
}
#[test]
fn cobol_report_configuration_main_frontend_and_borrowed_context_form_one_flow() {
    run_program(true);
}
#[test]
fn changed_definition_or_refused_source_stops_before_native_body() {
    let input = crate::report_spool::tests::fixture();
    let f = fixture();
    let printer = catalog_printer(&f, &input.file);
    let config = Config::new(
        printer.model(),
        &input.plan,
        "prtf_c_fixture",
        "QGPL/REPORTQ",
        "ORDERPRT",
    )
    .unwrap();
    let path = f.root.path().join("ORDAPP/REPORT");
    let changed = crate::report_spool::CompiledFile::compile(
        input.file.file().clone(),
        crate::report_spool::Kind::Printer,
        &input
            .file
            .source()
            .replace("ORDAPP - INFORME", "CHANGED - INFORME"),
    )
    .unwrap();
    std::fs::write(&path, changed.manifest()).unwrap();
    let mut transport = Commands {
        fixture: &f,
        calls: vec![],
    };
    assert!(
        run_with_transport(&config, "key", &mut transport, |_| panic!(
            "no native entry for changed definition"
        ))
        .is_err()
    );
    assert_eq!(transport.calls, ["L400DSPPRT"]);
    assert!(!f.root.path().join(".spool").exists());
}

#[test]
fn incompatible_c_entry_signature_is_a_build_error_not_a_runtime_guess() {
    let input = crate::report_spool::tests::fixture();
    let config = Config::new(
        &input.file,
        &input.plan,
        "bad_entry",
        "QGPL/REPORTQ",
        "ORDERPRT",
    )
    .unwrap();
    let out = tempfile::tempdir().unwrap();
    let source = out.path().join("bad.c");
    std::fs::write(&source, "int bad_entry(void){return 0;}\n").unwrap();
    let runtime = PathBuf::from(std::env::var_os("L400_PRTF_RUNTIME_LIB").unwrap());
    let result = crate::compiler::prtf::compile(&config, &source, out.path(), &runtime, false);
    let error = result.unwrap_err().to_string();
    assert!(
        error.contains("conflicting types"),
        "unexpected build failure: {error}"
    );
    evidence(
        serde_json::json!({"profile":"PRTFPGM1","invalid_C_signature_rejected":true,"diagnostic":error,"main_ELF_executed":false}),
    );
    assert!(!out.path().join("report-program/program").exists());
}

#[test]
fn generated_main_namespace_does_not_shadow_configured_c_entry() {
    let input = crate::report_spool::tests::fixture();
    let original = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src/service/spool/language_fixtures/producer.c"),
    )
    .unwrap();
    let runtime = PathBuf::from(std::env::var_os("L400_PRTF_RUNTIME_LIB").unwrap());
    for name in ["result", "configuration"] {
        let config =
            Config::new(&input.file, &input.plan, name, "QGPL/REPORTQ", "ORDERPRT").unwrap();
        let out = tempfile::tempdir().unwrap();
        let source = out.path().join("producer.c");
        std::fs::write(&source, original.replace("prtf_c_fixture", name)).unwrap();
        let elf =
            crate::compiler::prtf::compile(&config, &source, out.path(), &runtime, false).unwrap();
        assert!(crate::compiler::native_elf(
            &std::fs::read(&elf).unwrap(),
            crate::compiler::NativeArtifact::Program
        ));
        evidence(
            serde_json::json!({"profile":"PRTFPGM1","entry_identifier":name,"generated_main_compiled_after_namespace_fix":true,"main_ELF_executed":false,"ELF_sha256":spool::digest(&std::fs::read(elf).unwrap())}),
        );
    }
}
