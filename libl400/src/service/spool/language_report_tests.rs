//! Native record producers + real spool service/authority in private roots.
//! No installed program, job, history, recovery, writer or TCP service.
use super::*;
use crate::report_spool::{
    CatalogedPrinter, NativeContext, PreparedReport, ReportCollector, RpgReportBindings,
};
use std::{
    ffi::{CString, c_void},
    process::Command,
};
type Entry = unsafe extern "C" fn(*const *const NativeContext) -> i32;
struct Library(*mut c_void, bool);
impl Library {
    fn open(path: &Path) -> Self {
        let name = CString::new(path.as_os_str().as_encoded_bytes()).unwrap();
        let handle = unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
        if handle.is_null() {
            panic!(
                "Native fixture load: {}",
                unsafe { std::ffi::CStr::from_ptr(libc::dlerror()) }.to_string_lossy()
            );
        }
        Self(handle, true)
    }
    unsafe fn symbol<T: Copy>(&self, name: &str) -> T {
        let name = CString::new(name).unwrap();
        let symbol = unsafe { libc::dlsym(self.0, name.as_ptr()) };
        assert!(!symbol.is_null(), "missing native fixture symbol");
        assert_eq!(std::mem::size_of::<T>(), std::mem::size_of::<*mut c_void>());
        unsafe { std::mem::transmute_copy(&symbol) }
    }
}
impl Drop for Library {
    fn drop(&mut self) {
        if self.1 {
            assert_eq!(unsafe { libc::dlclose(self.0) }, 0);
        }
    }
}
fn evidence(value: serde_json::Value) {
    if let Some(path) = std::env::var_os("L400_NATIVE_EVIDENCE_DIR") {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(Path::new(&path).join("native-results.jsonl"))
            .unwrap();
        writeln!(f, "{value}").unwrap();
    }
}
fn compile(cobol: bool, model: &crate::report_spool::CompiledFile, out: &Path) -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for (name, format, prefix) in [("header", "HEADER", "hdr"), ("detail", "DETAIL", "dtl")] {
        let binding = &model.records()[format];
        std::fs::write(
            out.join(format!("{name}.h")),
            binding.c_header(prefix).unwrap(),
        )
        .unwrap();
        let sources = binding
            .cobol_bindings(&prefix.to_ascii_uppercase())
            .unwrap();
        for (suffix, source) in [
            ("record", sources.record),
            ("storage", sources.storage),
            ("procedures", sources.procedures),
        ] {
            std::fs::write(out.join(format!("{prefix}_{suffix}.cpy")), source).unwrap();
        }
    }
    let producer = root.join(if cobol {
        "src/service/spool/language_fixtures/producer.cob"
    } else {
        "src/service/spool/language_fixtures/producer.c"
    });
    let bridge = root.join("adapters/prtf_records_v1.c");
    let library = out.join(if cobol {
        "producer-cob.so"
    } else {
        "producer-c.so"
    });
    let link_bridge = if cobol {
        let object = out.join("prtf-records.o");
        let result = Command::new("cc")
            .args([
                "-std=c11",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-pedantic",
                "-fPIC",
                "-c",
            ])
            .arg(&bridge)
            .arg("-I")
            .arg(root.join("include"))
            .arg("-o")
            .arg(&object)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        object
    } else {
        bridge
    };
    if cobol {
        let object = out.join("producer-cob.o");
        let mut command =
            Command::new(std::env::var_os("L400_COBOL_COMPILER").expect("existing GnuCOBOL"));
        command
            .args([
                "-free",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-fstatic-call",
                "-c",
            ])
            .arg("-I")
            .arg(out)
            .arg(&producer)
            .arg("-o")
            .arg(&object);
        command.env(
            "COB_CFLAGS",
            format!("{} -fPIC", std::env::var("COB_CFLAGS").unwrap_or_default()),
        );
        let result = command.output().unwrap();
        evidence(
            serde_json::json!({"language":"COBOL","compiler":format!("{command:?}"),"compile_code":result.status.code(),"stderr":String::from_utf8_lossy(&result.stderr)}),
        );
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let lib = std::env::var_os("L400_COBOL_LIBDIR").expect("existing libcob dir");
        let result = Command::new("cc")
            .args(["-shared", "-o"])
            .arg(&library)
            .arg(&object)
            .arg(&link_bridge)
            .arg("-L")
            .arg(&lib)
            .arg("-lcob")
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    } else {
        let mut command = Command::new("cc");
        command
            .args([
                "-std=c11",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-pedantic",
                "-fPIC",
                "-shared",
            ])
            .arg("-I")
            .arg(out)
            .arg("-I")
            .arg(root.join("include"))
            .arg("-I")
            .arg(root.join("../format_bindings/include"))
            .arg(&producer)
            .arg(&link_bridge)
            .arg("-o")
            .arg(&library);
        let result = command.output().unwrap();
        evidence(
            serde_json::json!({"language":"C","compiler":format!("{command:?}"),"compile_code":result.status.code(),"stderr":String::from_utf8_lossy(&result.stderr)}),
        );
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
    evidence(
        serde_json::json!({"language":if cobol{"COBOL"}else{"C"},"library_sha256":spool::digest(&std::fs::read(&library).unwrap()),"bridge_sha256":spool::digest(&std::fs::read(root.join("adapters/prtf_records_v1.c")).unwrap())}),
    );
    library
}
struct Fixture {
    root: tempfile::TempDir,
    manager: Manager,
    session: Session,
    catalog: RwLock<()>,
}
fn fixture() -> Fixture {
    let root = tempfile::tempdir().unwrap();
    crate::bootstrap_l400_root(root.path()).unwrap();
    super::super::private_directory(&root.path().join(".jobs")).unwrap();
    super::super::private_directory(&root.path().join(".catalog-pending")).unwrap();
    let session = Session::create(
        root.path(),
        super::super::PeerCredentials {
            pid: std::process::id() as i32,
            uid: unsafe { libc::geteuid() },
            gid: unsafe { libc::getegid() },
        },
        None,
    )
    .unwrap();
    let outq = root.path().join("QGPL/REPORTQ");
    std::fs::write(&outq, []).unwrap();
    crate::context::with_context(&session.context, || {
        crate::catalog_object(&outq, "*OUTQ", Some("OUTQ"), Some("native report fixture"))
    })
    .unwrap();
    let manager = Manager::new(root.path());
    Fixture {
        root,
        manager,
        session,
        catalog: RwLock::new(()),
    }
}
fn catalog_printer(
    fixture: &Fixture,
    file: &crate::report_spool::CompiledFile,
) -> CatalogedPrinter {
    for name in [".catalog-stage", ".catalog-audit"] {
        super::super::private_directory(&fixture.root.path().join(name)).unwrap();
    }
    let library = fixture.root.path().join("ORDAPP");
    std::fs::create_dir(&library).unwrap();
    let source = library.join("QDDSSRC");
    std::fs::create_dir(&source).unwrap();
    std::fs::write(source.join("REPORT"), file.source()).unwrap();
    crate::context::with_context(&fixture.session.context, || {
        crate::catalog_object(
            &library,
            "*LIB",
            Some("LIB"),
            Some("synthetic source library"),
        )
        .unwrap();
        crate::catalog_object(&source, "*FILE", Some("SRC"), Some("synthetic DDS member")).unwrap();
    });
    fixture
        .manager
        .execute(
            &fixture.session,
            "CRTPRTF",
            "FILE(ORDAPP/REPORT) SRCFILE(ORDAPP/QDDSSRC) SRCMBR(REPORT)",
            &fixture.catalog,
            None,
        )
        .unwrap();
    CatalogedPrinter::resolve_with("ORDAPP/REPORT", |args| {
        fixture.manager.execute(
            &fixture.session,
            "L400DSPPRT",
            &args.join(" "),
            &fixture.catalog,
            None,
        )
    })
    .unwrap()
}
fn admit_and_query(
    fixture: &Fixture,
    printer: &CatalogedPrinter,
    language: &str,
    mut report: PreparedReport,
) {
    let manager = &fixture.manager;
    let session = &fixture.session;
    let catalog = &fixture.catalog;
    let text = report.text().to_string();
    assert_eq!(report.row_count(), 4);
    assert_eq!(report.page_count(), 2);
    assert_eq!(report.totals()["NETSUM"], "9007199254740992.20");
    assert_eq!(report.totals()["QTYSUM"], "10");
    let receipt = report
        .submit_cataloged_with(
            printer,
            "QGPL/REPORTQ",
            "native-report",
            "ORDERPRT",
            |args| manager.execute(&session, "L400PRTF", &args.join(" "), &catalog, None),
        )
        .unwrap();
    assert_eq!(receipt.uid, session.peer.uid);
    assert_eq!(receipt.profile, session.context.identity.profile);
    assert_eq!(receipt.session.as_str(), session.job_id);
    let response = manager
        .execute(
            &session,
            "DSPSPLF",
            &format!("SPLF({})", receipt.number),
            &catalog,
            None,
        )
        .unwrap();
    assert_eq!(
        response.tables[0].rows[0][1].as_deref(),
        Some(text.as_str())
    );
    assert_eq!(
        response.tables[0].rows[0][2].as_ref(),
        Some(&receipt.digest)
    );
    assert!(manager.workers.lock().unwrap().is_empty());
    evidence(
        serde_json::json!({"language":language,"producer_executed":true,"spool_Manager":"real fresh private root; current NSS/OUTQ authority","row_count":4,"pages":2,"NETSUM":report.totals()["NETSUM"],"QTYSUM":report.totals()["QTYSUM"],"spool_number":receipt.number,"digest":receipt.digest,"bytes":text.len(),"DSPSPLF_exact":true,"installed_worker_writer_history_recovery":false}),
    );
}
#[test]
fn native_c_records_reach_spool_and_ignored_callback_failure_cannot_print_partial() {
    let input = crate::report_spool::tests::fixture();
    let out = tempfile::tempdir().unwrap();
    let fixture = fixture();
    let printer = catalog_printer(&fixture, &input.file);
    let path = compile(false, printer.model(), out.path());
    let library = Library::open(&path);
    let entry: Entry = unsafe { library.symbol("prtf_c_fixture") };
    let mut collector = ReportCollector::new(printer.model(), &input.plan).unwrap();
    collector
        .with_native(|context| unsafe { entry(&context) })
        .unwrap();
    admit_and_query(&fixture, &printer, "C native", collector.finish().unwrap());
    let entry: Entry = unsafe { library.symbol("prtf_c_ignored_error") };
    let mut collector = ReportCollector::new(printer.model(), &input.plan).unwrap();
    assert!(
        collector
            .with_native(|context| unsafe { entry(&context) })
            .is_err()
    );
    assert!(collector.finish().is_err());
}
#[test]
fn native_cobol_generated_records_reach_authenticated_spool_and_query() {
    let input = crate::report_spool::tests::fixture();
    let build =
        std::env::var_os("L400_NATIVE_BUILD_DIR").expect("private native fixture build directory");
    std::fs::create_dir_all(&build).unwrap();
    let out = tempfile::tempdir_in(build).unwrap().keep();
    let fixture = fixture();
    let printer = catalog_printer(&fixture, &input.file);
    let path = compile(true, printer.model(), &out);
    let mut library = Library::open(&path);
    // libcob has process-wide runtime registrations; do not dlclose its code
    // while this Rust test process continues. Keep artifacts until process exit.
    library.1 = false;
    let init: unsafe extern "C" fn(i32, *mut *mut std::ffi::c_char) =
        unsafe { library.symbol("cob_init") };
    let tidy: unsafe extern "C" fn() -> i32 = unsafe { library.symbol("cob_tidy") };
    let entry: Entry = unsafe { library.symbol("prtf_cob_fixture") };
    unsafe { init(0, std::ptr::null_mut()) };
    let mut collector = ReportCollector::new(printer.model(), &input.plan).unwrap();
    let result = collector.with_native(|context| {
        let code = unsafe { entry(&context) };
        assert_eq!(unsafe { tidy() }, 0); // release native module state while context is still borrowed
        code
    });
    result.unwrap();
    admit_and_query(
        &fixture,
        &printer,
        "GnuCOBOL native",
        collector.finish().unwrap(),
    );
}
#[test]
fn interpreted_rpg_qualified_outputs_use_real_bindings_then_same_spool_flow() {
    let input = crate::report_spool::tests::fixture();
    let fixture = fixture();
    let printer = catalog_printer(&fixture, &input.file);
    let mut source = "**free\ndcl-ds Header qualified;\n QUERY char(64);\nend-ds;\n".to_string();
    for n in 1..=4 {
        source += &format!(
            "dcl-ds Line{n} qualified;\n ID char(10);\n NAME char(64);\n PRICE packed(8:2);\n QTY packed(10:0);\n AMOUNT packed(18:2);\nend-ds;\n"
        );
    }
    source += "Header.QUERY='NATIVE';\n";
    for (i, amount) in ["9007199254740992.13", "0.07", "-0.10", "0.10"]
        .iter()
        .enumerate()
    {
        let n = i + 1;
        source += &format!(
            "Line{n}.ID='ORDER'; Line{n}.NAME='Synthetic order'; Line{n}.PRICE=1.00; Line{n}.QTY={n}; Line{n}.AMOUNT={amount};\n"
        );
    }
    let program = l400_rpg_frontend::Program::compile(&source).unwrap();
    let mut collector = ReportCollector::new(printer.model(), &input.plan).unwrap();
    let bindings = RpgReportBindings::bind(
        &program,
        &collector,
        Some("HEADER"),
        &["LINE1", "LINE2", "LINE3", "LINE4"],
    )
    .unwrap();
    let execution = program.execute(&Default::default()).unwrap();
    bindings.collect(&execution, &mut collector).unwrap();
    admit_and_query(
        &fixture,
        &printer,
        "RPG interpreted",
        collector.finish().unwrap(),
    );
}

#[test]
fn catalog_identity_or_content_change_blocks_spool_before_admission() {
    for replace_id in [false, true] {
        let input = crate::report_spool::tests::fixture();
        let fixture = fixture();
        let printer = catalog_printer(&fixture, &input.file);
        let path = fixture.root.path().join("ORDAPP/REPORT");
        if replace_id {
            xattr::set(&path, object::L400_ID_ATTR, b"different-fixture-id").unwrap();
        } else {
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
        }
        let mut report = input.prepare();
        let result =
            report.submit_cataloged_with(&printer, "QGPL/REPORTQ", "stale", "ORDERPRT", |args| {
                fixture.manager.execute(
                    &fixture.session,
                    "L400PRTF",
                    &args.join(" "),
                    &fixture.catalog,
                    None,
                )
            });
        assert!(result.is_err());
        assert!(report.attempted());
        assert!(!fixture.root.path().join(".spool").exists());
    }
}
#[test]
fn catalog_resolution_rejects_wrong_type_name_or_current_identity() {
    let input = crate::report_spool::tests::fixture();
    let mut fixture = fixture();
    let _printer = catalog_printer(&fixture, &input.file);
    let path = fixture.root.path().join("ORDAPP/REPORT");
    xattr::set(&path, "user.l400.objtype", b"*PGM").unwrap();
    assert!(
        fixture
            .manager
            .execute(
                &fixture.session,
                "L400DSPPRT",
                "PRTF(ORDAPP/REPORT)",
                &fixture.catalog,
                None
            )
            .is_err()
    );
    xattr::set(&path, "user.l400.objtype", b"*FILE").unwrap();
    let wrong = crate::report_spool::CompiledFile::compile(
        crate::report_spool::FileName::new("ORDAPP", "OTHER").unwrap(),
        crate::report_spool::Kind::Printer,
        input.file.source(),
    )
    .unwrap();
    std::fs::write(&path, wrong.manifest()).unwrap();
    assert!(
        fixture
            .manager
            .execute(
                &fixture.session,
                "L400DSPPRT",
                "PRTF(ORDAPP/REPORT)",
                &fixture.catalog,
                None
            )
            .is_err()
    );
    std::fs::write(&path, input.file.manifest()).unwrap();
    fixture.session.context.identity.profile.push_str("STALE");
    assert!(
        fixture
            .manager
            .execute(
                &fixture.session,
                "L400DSPPRT",
                "PRTF(ORDAPP/REPORT)",
                &fixture.catalog,
                None
            )
            .is_err()
    );
    assert!(!fixture.root.path().join(".spool").exists());
    fixture.session.context.identity =
        crate::identity::account_identity(fixture.session.peer.uid, fixture.session.peer.gid)
            .unwrap();
    let printer = CatalogedPrinter::resolve_with("ORDAPP/REPORT", |args| {
        fixture.manager.execute(
            &fixture.session,
            "L400DSPPRT",
            &args.join(" "),
            &fixture.catalog,
            None,
        )
    })
    .unwrap();
    xattr::set(
        &fixture.root.path().join("QSYS/L400SPOOL"),
        "user.l400.cmd.schema",
        b"93",
    )
    .unwrap();
    let mut report = input.prepare();
    assert!(
        report
            .submit_cataloged_with(
                &printer,
                "QGPL/REPORTQ",
                "stale-command",
                "ORDERPRT",
                |args| fixture.manager.execute(
                    &fixture.session,
                    "L400PRTF",
                    &args.join(" "),
                    &fixture.catalog,
                    None
                )
            )
            .is_err()
    );
    assert!(!fixture.root.path().join(".spool").exists());
}
#[test]
fn public_catalog_client_resolves_and_submits_over_private_transport_to_real_handlers() {
    use std::os::unix::net::UnixListener;
    let input = crate::report_spool::tests::fixture();
    let fixture = fixture();
    let _printer = catalog_printer(&fixture, &input.file);
    let socket = fixture.root.path().join("catalog-fixture.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let worker = std::thread::spawn(move || {
        let mut session = crate::service::RuntimeSession::new(socket);
        let printer = CatalogedPrinter::resolve(&mut session, "ORDAPP/REPORT").unwrap();
        let report = PreparedReport::prepare(
            printer.model(),
            &input.plan,
            Some(&input.header),
            &input.records,
        )
        .unwrap();
        let mut report = report;
        report
            .submit_cataloged(
                &mut session,
                &printer,
                "QGPL/REPORTQ",
                "wire-report",
                "ORDERPRT",
            )
            .unwrap()
    });
    let (mut stream, _) = listener.accept().unwrap();
    let mut commands = vec![];
    for _ in 0..2 {
        let request: crate::service::Request = crate::service::read_frame(&mut stream).unwrap();
        assert!(request.structured);
        commands.push(request.command.clone());
        let response = fixture
            .manager
            .execute(
                &fixture.session,
                &request.command,
                &request.arguments.join(" "),
                &fixture.catalog,
                None,
            )
            .unwrap();
        crate::service::write_frame(&mut stream, &response).unwrap();
    }
    let receipt = worker.join().unwrap();
    assert_eq!(commands, ["L400DSPPRT", "L400PRTF"]);
    let response = fixture
        .manager
        .execute(
            &fixture.session,
            "DSPSPLF",
            &format!("SPLF({})", receipt.number),
            &fixture.catalog,
            None,
        )
        .unwrap();
    assert!(
        response.tables[0].rows[0][1]
            .as_ref()
            .unwrap()
            .contains("9007199254740992.20")
    );
}
