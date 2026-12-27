//! Native RPG producer runs only as an ordinary in-process function. Main is inspected.
use super::*;
use crate::report_spool::program::{Config, Rpg, Transport, run_with_transport};
struct Commands<'a>(&'a Fixture, Vec<String>);
impl Transport for Commands<'_> {
    fn command(&mut self, name: &str, args: &[String]) -> io::Result<Response> {
        self.1.push(name.into());
        self.0.manager.execute(
            &self.0.session,
            name,
            &args.join(" "),
            &self.0.catalog,
            None,
        )
    }
}
#[test]
fn native_rpg_report_main_compiles_and_producer_submits_consistent_pages_with_typed_inputs() {
    let input = crate::report_spool::tests::fixture();
    let f = fixture();
    let printer = catalog_printer(&f, &input.file);
    let config = Config::new_rpg(
        printer.model(),
        &input.plan,
        Rpg {
            prefix: "rpgentry".into(),
            header: Some("HEADER".into()),
            details: (1..=4).map(|i| format!("LINE{i}")).collect(),
            parameters: vec!["INPUTPRICE".into(), "INPUTQTY".into()],
        },
        "QGPL/REPORTQ",
        "RPGREPORT",
    )
    .unwrap();
    let source = include_str!("../../../../../examples/native_rpg_report/report.rpgle");
    let build = l400_rpg_frontend::report::ReportBuild::compile(source, &config).unwrap();
    let out = tempfile::tempdir_in(std::env::var_os("L400_NATIVE_BUILD_DIR").unwrap()).unwrap();
    let config_path = out.path().join("report.json");
    std::fs::write(&config_path, config.encode().unwrap()).unwrap();
    let source_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/native_rpg_report/report.rpgle");
    let tool = std::env::var_os("L400_PRTF_RPG400C").unwrap();
    let capture = Command::new(&tool)
        .args(["--mode", "capture", "--input"])
        .arg(&source_path)
        .args([
            "--profile",
            "free",
            "--prefix",
            "rpgentry",
            "--parameters",
            "INPUTPRICE,INPUTQTY",
            "--results",
            "-",
        ])
        .output()
        .unwrap();
    assert!(
        capture.status.success(),
        "{}",
        String::from_utf8_lossy(&capture.stderr)
    );
    let binding_path = out.path().join("entry.bindings");
    std::fs::write(&binding_path, &capture.stdout).unwrap();
    let frontend = PathBuf::from(std::env::var_os("L400_PRTF_RPG_RLIB").unwrap());
    let runtime = PathBuf::from(std::env::var_os("L400_PRTF_RUNTIME_RLIB").unwrap());
    let rustc = std::env::var_os("RUSTC").unwrap();
    let elf = out.path().join("report-main");
    let compiled = Command::new(&tool)
        .arg("--input")
        .arg(&source_path)
        .arg("--output")
        .arg(&elf)
        .arg("--bindings")
        .arg(&binding_path)
        .arg("--prtf-config")
        .arg(&config_path)
        .arg("--frontend-rlib")
        .arg(&frontend)
        .arg("--frontend-dependencies")
        .arg(frontend.parent().unwrap())
        .arg("--frontend-sha256")
        .arg(spool::digest(&std::fs::read(&frontend).unwrap()))
        .arg("--runtime-rlib")
        .arg(&runtime)
        .arg("--runtime-dependencies")
        .arg(runtime.parent().unwrap())
        .arg("--runtime-sha256")
        .arg(spool::digest(&std::fs::read(&runtime).unwrap()))
        .arg("--rustc")
        .arg(&rustc)
        .output()
        .unwrap();
    assert!(
        compiled.status.success(),
        "{} {}",
        String::from_utf8_lossy(&compiled.stdout),
        String::from_utf8_lossy(&compiled.stderr)
    );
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
    for symbol in ["main", config.entry.as_str()] {
        assert!(
            symbols
                .lines()
                .any(|l| l.split_whitespace().next() == Some(symbol)),
            "missing {symbol}: {symbols}"
        );
    }
    // Same generated native body and output bridge; no main/worker/CALL execution.
    let mut module = build.module().unwrap();
    module.push_str(r#"
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fixture_arguments(context:*const *const std::ffi::c_void,mode:u32)->i32 {
    let compiled=program().unwrap();
    let bindings=native::entry::Bindings::for_native(&compiled,&["INPUTPRICE","INPUTQTY"],&[]).unwrap();
    let args=match mode {0=>vec!["1.25","3"],1=>vec!["9007199254740992.13","2"],_=>vec!["invalid","3"]};
    let Ok(inputs)=bindings.arguments(args.into_iter().map(std::ffi::OsString::from)) else{return 1};
    unsafe{l400_report_with_inputs(context,&inputs)}
}
"#);
    let generated = out.path().join("producer.rs");
    std::fs::write(&generated, &module).unwrap();
    let library = out.path().join("producer.so");
    let compiled = Command::new(&rustc)
        .args([
            "--edition=2024",
            "--crate-type=cdylib",
            "-C",
            "panic=abort",
            "-C",
            "debuginfo=0",
        ])
        .arg("--extern")
        .arg(format!("l400_rpg_frontend={}", frontend.display()))
        .arg("-L")
        .arg(format!(
            "dependency={}",
            frontend.parent().unwrap().display()
        ))
        .arg("-C")
        .arg(format!(
            "link-arg={}",
            Path::new(env!("OUT_DIR"))
                .join("libl400_prtf_records.a")
                .display()
        ))
        .arg(&generated)
        .arg("-o")
        .arg(&library)
        .output()
        .unwrap();
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let library = Library::open(&library);
    let entry: Entry = unsafe { library.symbol(&config.entry) };
    let args: unsafe extern "C" fn(*const *const NativeContext, u32) -> i32 =
        unsafe { library.symbol("fixture_arguments") };
    let mut numbers = vec![];
    for (mode, total) in [(None, "9007199254740992.20"), (Some(0), "3.82")] {
        let mut commands = Commands(&f, vec![]);
        let receipt = run_with_transport(
            &config,
            if mode.is_none() {
                "native-defaults"
            } else {
                "native-args"
            },
            &mut commands,
            |ctx| unsafe {
                match mode {
                    None => entry(ctx),
                    Some(n) => args(ctx, n),
                }
            },
        )
        .unwrap();
        numbers.push(receipt.number);
        assert_eq!(commands.1, ["L400DSPPRT", "L400PRTF"]);
        let response = f
            .manager
            .execute(
                &f.session,
                "DSPSPLF",
                &format!("SPLF({})", receipt.number),
                &f.catalog,
                None,
            )
            .unwrap();
        let text = response.tables[0].rows[0][1].as_deref().unwrap();
        assert!(text.contains(total), "{text}");
        let total_line = text
            .lines()
            .find(|line| line.starts_with("SELECTION TOTAL"))
            .unwrap();
        assert_eq!(
            total_line[87..107].trim(),
            if mode.is_none() { "10" } else { "12" }
        );
        let positions = (1..=4)
            .map(|n| text.find(&format!("ORDER{n}")).unwrap())
            .collect::<Vec<_>>();
        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!(text.matches('\x0c').count(), 1);
    }
    for mode in [1, 2] {
        let mut commands = Commands(&f, vec![]);
        assert!(
            run_with_transport(
                &config,
                &format!("rejected-{mode}"),
                &mut commands,
                |ctx| unsafe { args(ctx, mode) }
            )
            .is_err()
        );
        assert_eq!(commands.1, ["L400DSPPRT"]);
    }
    evidence(
        serde_json::json!({"profile":"PRTFPGM2","language":"RPG native free","producer":"actual rpg400c","main_ELF_compiled_inspected":true,"main_ELF_executed":false,"native_body_executed_in_process":true,"source_interpreter":false,"actual_catalog_spool_handlers":true,"spool_numbers":numbers,"pages":2,"default_total":"9007199254740992.20","typed_total":"3.82","invalid_argument_and_decimal_overflow_no_submission":true,"ELF_sha256":spool::digest(&std::fs::read(&elf).unwrap())}),
    );
    if let Some(e) = std::env::var_os("L400_NATIVE_EVIDENCE_DIR") {
        std::fs::write(
            Path::new(&e).join("rpg-report-main.rs"),
            build.linked_module().unwrap(),
        )
        .unwrap();
        std::fs::write(
            Path::new(&e).join("rpg-report-config.json"),
            config.encode().unwrap(),
        )
        .unwrap();
    }
}
