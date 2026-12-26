use l400_format_file::{Catalog, CompiledFile, FileName, Kind, MAX_MANIFEST_BYTES};
use l400_rpg_frontend::record_build::{Binding, RecordBuild};
use std::{
    path::PathBuf,
    process::{Command, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
};
const SOURCE: &str = include_str!("../examples/line_amount.rpgle");
const DISPLAY: &str = include_str!("../../examples/order_entry_memory/display.dds");
const PRINTER: &str = include_str!("../../examples/order_entry_memory/report.dds");
fn files() -> (CompiledFile, CompiledFile) {
    (
        CompiledFile::compile(
            FileName::new("ORDAPP", "ORDDSP").unwrap(),
            Kind::Display,
            DISPLAY,
        )
        .unwrap(),
        CompiledFile::compile(
            FileName::new("ORDAPP", "ORDPRT").unwrap(),
            Kind::Printer,
            PRINTER,
        )
        .unwrap(),
    )
}
fn build(source: &str) -> (RecordBuild, Catalog) {
    let (d, p) = files();
    let input = Binding {
        structure: "Item".into(),
        reference: d.reference("ITEM").unwrap(),
    };
    let output = Binding {
        structure: "Detail".into(),
        reference: p.reference("DETAIL").unwrap(),
    };
    let catalog = Catalog::new([d, p]).unwrap();
    (
        RecordBuild::compile(
            FileName::new("ORDAPP", "ORDLINE").unwrap(),
            source,
            input,
            output,
            &catalog,
        )
        .unwrap(),
        catalog,
    )
}
#[test]
fn capture_load_generates_identical_native_module_and_header_with_exact_source() {
    let (b, c) = build(SOURCE);
    let bytes = b.manifest();
    let loaded = RecordBuild::from_manifest(&bytes, &c).unwrap();
    assert_eq!(loaded.manifest(), bytes);
    assert_eq!(loaded.source(), SOURCE);
    assert_eq!(loaded.name().to_string(), "ORDAPP/ORDLINE");
    assert_eq!(loaded.input().structure, "ITEM");
    assert_eq!(loaded.output().structure, "DETAIL");
    assert_eq!(
        loaded.header("ordline").unwrap(),
        b.header("ordline").unwrap()
    );
    assert_eq!(
        loaded.rust_module("ordline").unwrap(),
        b.rust_module("ordline").unwrap()
    );
}
#[test]
fn length_delimited_source_keeps_crlf_no_final_newline_and_marker_text() {
    let source = SOURCE
        .trim_end()
        .replace('\n', "\r\n")
        .replace("**free\r\n", "**free\r\n// END SOURCE INPUT OUTPUT\r\n");
    let (b, c) = build(&source);
    assert_eq!(
        RecordBuild::from_manifest(&b.manifest(), &c)
            .unwrap()
            .source(),
        source
    );
}
#[test]
fn loaded_program_actually_transforms_records_then_real_printer_renders() {
    let (b, c) = build(SOURCE);
    let loaded = RecordBuild::from_manifest(&b.manifest(), &c).unwrap();
    let i = loaded.input_adapter();
    let o = loaded.output_adapter();
    let row = l400_prtf::Values::from([
        ("ID".into(), "A1".into()),
        ("NAME".into(), "Widget".into()),
        ("PRICE".into(), "0.10".into()),
        ("QTY".into(), "1".into()),
        ("ACTIVE".into(), "Y".into()),
    ]);
    let input = i.binding().encode(&row).unwrap();
    let output = loaded
        .program()
        .execute_records(&[(i, &input)])
        .unwrap()
        .encode_record(o)
        .unwrap();
    let values = o.binding().decode(&output).unwrap();
    assert_eq!(values["QTY"], "2");
    assert_eq!(values["AMOUNT"], "0.20");
    let printer = c
        .resolve(&loaded.output().reference)
        .unwrap()
        .file
        .printer()
        .unwrap();
    let report = l400_prtf::render(
        printer,
        &l400_prtf::ReportPlan {
            size: l400_prtf::PageSize::new(6, 132).unwrap(),
            header: Some("HEADER".into()),
            detail: "DETAIL".into(),
            total: Some("TOTAL".into()),
            sums: vec![
                l400_prtf::SumBinding {
                    source: "AMOUNT".into(),
                    target: "NETSUM".into(),
                },
                l400_prtf::SumBinding {
                    source: "QTY".into(),
                    target: "QTYSUM".into(),
                },
            ],
        },
        &l400_prtf::Values::from([("QUERY".into(), "Widget".into())]),
        &[values],
    )
    .unwrap();
    assert_eq!(report.totals["NETSUM"], "0.20");
}
#[test]
fn missing_and_structurally_changed_dds_are_rejected_while_layout_can_change() {
    let (b, _) = build(SOURCE);
    let bytes = b.manifest();
    let (d, _) = files();
    assert!(RecordBuild::from_manifest(&bytes, &Catalog::new([d]).unwrap()).is_err());
    let (_, p) = files();
    let d = CompiledFile::compile(
        FileName::new("ORDAPP", "ORDDSP").unwrap(),
        Kind::Display,
        &DISPLAY.replace("8S 2O", "8S 3O"),
    )
    .unwrap();
    assert!(RecordBuild::from_manifest(&bytes, &Catalog::new([d, p]).unwrap()).is_err());
    let (_, p) = files();
    let d = CompiledFile::compile(
        FileName::new("ORDAPP", "ORDDSP").unwrap(),
        Kind::Display,
        &DISPLAY.replace("  1 80", "  2 80"),
    )
    .unwrap();
    let c = Catalog::new([d, p]).unwrap();
    assert_eq!(
        RecordBuild::from_manifest(&bytes, &c).unwrap().manifest(),
        bytes
    );
}
#[test]
fn source_and_structure_are_rechecked_before_any_native_emission() {
    let (b, c) = build(SOURCE);
    let bytes = b.manifest();
    let text = String::from_utf8(bytes.clone()).unwrap();
    for (from, to) in [
        ("INPUT ITEM", "INPUT NONE"),
        ("OUTPUT DETAIL", "OUTPUT ITEM"),
        ("packed(18:2)", "packed(17:2)"),
        ("PROFILE RPG-FREE1-RECORDS1", "PROFILE IBM-ILE"),
        ("TYPE *PGM", "TYPE *FILE"),
        ("PROGRAM ORDAPP", "PROGRAM *LIBL"),
    ] {
        assert!(
            RecordBuild::from_manifest(text.replace(from, to).as_bytes(), &c).is_err(),
            "{from}"
        );
    }
}
#[test]
fn incomplete_noncanonical_and_oversized_build_descriptions_fail() {
    let (b, c) = build(SOURCE);
    let bytes = b.manifest();
    for n in [0, 1, 22, bytes.len() / 2, bytes.len() - 1] {
        assert!(RecordBuild::from_manifest(&bytes[..n], &c).is_err());
    }
    let mut bad = bytes.clone();
    bad.extend_from_slice(b"extra\n");
    assert!(RecordBuild::from_manifest(&bad, &c).is_err());
    assert!(RecordBuild::from_manifest(&vec![b' '; MAX_MANIFEST_BYTES + 1], &c).is_err());
    let text = String::from_utf8(bytes).unwrap();
    assert!(
        RecordBuild::from_manifest(text.replace("INPUT ITEM ", "INPUT  ITEM ").as_bytes(), &c)
            .is_err()
    );
}
static UNIQUE: AtomicUsize = AtomicUsize::new(0);
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
        let id = UNIQUE.fetch_add(1, Ordering::SeqCst);
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = root.join(format!("record-build-{nonce}-{id}"));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn path(&self, name: &str) -> String {
        self.0.join(name).to_str().unwrap().to_string()
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        assert!(self.0.parent() == Some(std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))));
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}
fn cli(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_rpg-record-build"))
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}
#[test]
fn cli_capture_check_emit_share_validated_description_and_never_auto_open_references() {
    let tmp = Temp::new();
    let (d, p) = files();
    let ds = tmp.path("display.file");
    let pr = tmp.path("printer.file");
    let src = tmp.path("line.rpgle");
    let build = tmp.path("line.build");
    std::fs::write(&ds, d.manifest()).unwrap();
    std::fs::write(&pr, p.manifest()).unwrap();
    std::fs::write(&src, SOURCE).unwrap();
    let out = cli(&[
        "capture",
        "--program",
        "ORDAPP/ORDLINE",
        "--source",
        &src,
        "--input",
        "Item=ORDAPP/ORDDSP/ITEM",
        "--output",
        "Detail=ORDAPP/ORDPRT/DETAIL",
        "--file",
        &ds,
        "--file",
        &pr,
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    std::fs::write(&build, &out.stdout).unwrap();
    let checked = cli(&["check", "--manifest", &build, "--file", &ds, "--file", &pr]);
    assert!(checked.status.success());
    assert!(String::from_utf8_lossy(&checked.stdout).contains("INPUT ITEM ORDAPP/ORDDSP/ITEM"));
    for part in ["header", "rust"] {
        let out = cli(&[
            "emit",
            "--manifest",
            &build,
            "--prefix",
            "ordline",
            "--part",
            part,
            "--file",
            &ds,
            "--file",
            &pr,
        ]);
        assert!(out.status.success());
        assert!(!out.stdout.is_empty());
    }
    let out = cli(&["check", "--manifest", &build, "--file", &ds]);
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    assert!(
        std::fs::read(&build)
            .unwrap()
            .starts_with(b"L400RPGRECORD1\n")
    );
}
#[test]
fn cli_rejects_bad_options_oversized_source_and_changed_schema_before_stdout() {
    let tmp = Temp::new();
    let (d, p) = files();
    let ds = tmp.path("d.file");
    let pr = tmp.path("p.file");
    let src = tmp.path("source");
    std::fs::write(&ds, d.manifest()).unwrap();
    std::fs::write(&pr, p.manifest()).unwrap();
    std::fs::write(&src, vec![b'A'; 65537]).unwrap();
    for args in [
        vec![
            "capture",
            "--program",
            "ORDAPP/ORDLINE",
            "--source",
            &src,
            "--input",
            "Item=ORDAPP/ORDDSP/ITEM",
            "--output",
            "Detail=ORDAPP/ORDPRT/DETAIL",
            "--file",
            &ds,
            "--file",
            &pr,
        ],
        vec![
            "check",
            "--manifest",
            "unused",
            "--manifest",
            "unused",
            "--file",
            &ds,
        ],
        vec![
            "emit",
            "--manifest",
            "unused",
            "--prefix",
            "ordline",
            "--part",
            "unknown",
            "--file",
            &ds,
        ],
        vec![
            "check",
            "--manifest",
            "unused",
            "--unknown",
            "arg",
            "--file",
            &ds,
        ],
    ] {
        let out = cli(&args);
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
    }
    std::fs::write(&src, SOURCE).unwrap();
    let changed = CompiledFile::compile(
        FileName::new("ORDAPP", "ORDDSP").unwrap(),
        Kind::Display,
        &DISPLAY.replace("8S 2O", "8S 3O"),
    )
    .unwrap();
    std::fs::write(&ds, changed.manifest()).unwrap();
    let out = cli(&[
        "capture",
        "--program",
        "ORDAPP/ORDLINE",
        "--source",
        &src,
        "--input",
        "Item=ORDAPP/ORDDSP/ITEM",
        "--output",
        "Detail=ORDAPP/ORDPRT/DETAIL",
        "--file",
        &ds,
        "--file",
        &pr,
    ]);
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
}
