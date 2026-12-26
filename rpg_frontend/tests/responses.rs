#[path = "../examples/support/response_build.rs"]
mod demo;
#[path = "../../format_bindings/tests/response_native/model.rs"]
mod model;
use l400_format_file::{Catalog, MAX_MANIFEST_BYTES};
use l400_rpg_frontend::{Program, response::RowSelection, response_build::ResponseBuild};
use std::{
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};
fn output(mode: u32, selection: RowSelection) -> l400_prtf::Values {
    let (build, _) = demo::build(demo::SOURCE, demo::DISPLAY).unwrap();
    let wire = model::binding()
        .encode(&model::reply(mode).unwrap())
        .unwrap();
    let result = build
        .base()
        .program()
        .execute_response(build.adapter(), &wire, selection)
        .unwrap();
    build
        .base()
        .output_adapter()
        .binding()
        .decode(&result.encode_record(build.base().output_adapter()).unwrap())
        .unwrap()
}
#[test]
fn actual_responses_drive_rpg_metadata_rows_and_exact_values_without_retained_inputs() {
    for (mode, key, indicator, flag, count, index, value, qty) in [
        (0, "17", "91", "1", "2", "1", "9007199254740997.09", "5"),
        (1, "12", "12", "0", "0", "65535", "777.77", "0"),
        (2, "17", "91", "1", "0", "65535", "9007199254740992.04", "0"),
        (3, "18", "0", "1", "2", "1", "9007199254740997.09", "5"),
    ] {
        let v = output(mode, RowSelection::Selected);
        for (name, want) in [
            ("KEY", key),
            ("INDICATOR", indicator),
            ("HASDATA", flag),
            ("ROWCOUNT", count),
            ("ROWINDEX", index),
            ("VALUE", value),
            ("QTY", qty),
        ] {
            assert_eq!(v[name], want);
        }
    }
}
#[test]
fn explicit_row_none_selected_and_index_preserve_original_selection_separately() {
    let v = output(0, RowSelection::Index(0));
    assert_eq!(v["ROWINDEX"], "0");
    assert_eq!(v["SELECTED"], "1");
    assert_eq!(v["ROWID"].trim_end(), "A1");
    assert_eq!(v["VALUE"], "9007199254741002.54");
    let v = output(0, RowSelection::None);
    assert_eq!(v["ROWINDEX"], "65535");
    assert_eq!(v["SELECTED"], "1");
    assert_eq!(v["QTY"], "0");
    assert_eq!(v["VALUE"], "9007199254740992.04");
}
#[test]
fn invalid_response_and_unavailable_rows_fail_before_rpg_body() {
    let source = demo::SOURCE.replace(
        "Result.VALUE=Main.AMOUNT+0.01;",
        "Result.VALUE=9999999999999999.99+1;",
    );
    let (b, _) = demo::build(&source, demo::DISPLAY).unwrap();
    let good = model::binding().encode(&model::reply(0).unwrap()).unwrap();
    let mut bad = good.clone();
    bad[10] = 1;
    let e = b
        .base()
        .program()
        .execute_response(b.adapter(), &bad, RowSelection::Selected)
        .unwrap_err();
    assert_eq!(e.line, 1);
    assert!(e.message.contains("DDS response"));
    for (mode, index) in [(0, 2), (1, 0), (2, 0)] {
        let wire = model::binding()
            .encode(&model::reply(mode).unwrap())
            .unwrap();
        let e = b
            .base()
            .program()
            .execute_response(b.adapter(), &wire, RowSelection::Index(index))
            .unwrap_err();
        assert_eq!(e.line, 1);
        assert!(e.message.contains("row"));
    }
    assert!(
        b.base()
            .program()
            .execute_response(b.adapter(), &good, RowSelection::Selected)
            .unwrap_err()
            .line
            > 1
    );
}
#[test]
fn exact_ds_types_and_pure_profile_are_checked_before_binding() {
    for source in [
        demo::SOURCE.replace("HASDATA char(1)", "HASDATA ind"),
        demo::SOURCE.replace("ROWINDEX packed(5:0)", "ROWINDEX int(5)"),
        demo::SOURCE.replace("QTY packed(10:0)", "QTY packed(9:0)"),
    ] {
        assert!(demo::build(&source, demo::DISPLAY).is_err());
    }
    let (b, _) = demo::build(demo::SOURCE, demo::DISPLAY).unwrap();
    let p = b.base().program();
    assert!(
        p.bind_response(b.adapter().binding(), "Reply", "Main", None)
            .is_err()
    );
    assert!(
        p.bind_response(b.adapter().binding(), "Reply", "Reply", Some("Line"))
            .is_err()
    );
    let changed =
        Program::compile(&demo::SOURCE.replace("AMOUNT packed(18:2)", "AMOUNT packed(17:2)"))
            .unwrap();
    let wire = model::binding().encode(&model::reply(0).unwrap()).unwrap();
    assert!(
        changed
            .execute_response(b.adapter(), &wire, RowSelection::Selected)
            .is_err()
    );
}
#[test]
fn build_roundtrip_captures_source_roles_response_contract_and_native_pair() {
    let (b, c) = demo::build(demo::SOURCE, demo::DISPLAY).unwrap();
    let bytes = b.manifest();
    let loaded = ResponseBuild::from_manifest(&bytes, &c).unwrap();
    assert_eq!(bytes, loaded.manifest());
    assert_eq!(
        b.header("handle").unwrap(),
        loaded.header("handle").unwrap()
    );
    assert_eq!(
        b.rust_module("handle").unwrap(),
        loaded.rust_module("handle").unwrap()
    );
    assert_eq!(loaded.adapter().control().structure(), "REPLY");
    assert!(loaded.header("handle").unwrap().contains("handle_response"));
    let source = demo::SOURCE.replace('\n', "\r\n");
    let (b, c) = demo::build(&source, demo::DISPLAY).unwrap();
    assert_eq!(
        ResponseBuild::from_manifest(&b.manifest(), &c)
            .unwrap()
            .base()
            .source(),
        source
    );
}
#[test]
fn build_rejects_changed_keys_unchanged_record_layout_and_noncanonical_manifest() {
    let (b, _) = demo::build(demo::SOURCE, demo::DISPLAY).unwrap();
    let bytes = b.manifest();
    let (d, p) = demo::files(&demo::DISPLAY.replace("CF17", "CA17")).unwrap();
    assert!(ResponseBuild::from_manifest(&bytes, &Catalog::new([d, p]).unwrap()).is_err());
    let (_, c) = demo::build(demo::SOURCE, demo::DISPLAY).unwrap();
    for bad in [
        bytes[..bytes.len() - 1].to_vec(),
        [bytes.clone(), b"extra".to_vec()].concat(),
        String::from_utf8(bytes.clone())
            .unwrap()
            .replace("CONTROL REPLY", "CONTROL reply")
            .into_bytes(),
        vec![b' '; MAX_MANIFEST_BYTES + 1],
    ] {
        assert!(ResponseBuild::from_manifest(&bad, &c).is_err());
    }
}
#[test]
fn main_only_build_and_namespace_limits_are_explicit() {
    let (b, c) = demo::build(demo::SOURCE, demo::DISPLAY).unwrap();
    let main = ResponseBuild::compile(b.base().clone(), "Reply", None, &c).unwrap();
    let wire = main
        .adapter()
        .binding()
        .encode(&model::reply(2).unwrap())
        .unwrap();
    let result = main
        .base()
        .program()
        .execute_response(main.adapter(), &wire, RowSelection::Selected)
        .unwrap();
    assert_eq!(result.text("RESULT.VALUE").unwrap(), "9007199254740992.04");
    assert!(main.header("handle").is_ok());
    assert!(b.header(&"x".repeat(29)).is_err());
    assert!(b.rust_module("bad;name").is_err());
}
static NEXT: AtomicUsize = AtomicUsize::new(0);
struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}
fn fixture() -> (Temp, ResponseBuild) {
    let path = std::env::temp_dir().join(format!(
        "l400-rpg-response-cli-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir(&path).unwrap();
    let (d, p) = demo::files(demo::DISPLAY).unwrap();
    std::fs::write(path.join("display"), d.manifest()).unwrap();
    std::fs::write(path.join("printer"), p.manifest()).unwrap();
    std::fs::write(path.join("source"), demo::SOURCE).unwrap();
    let (b, _) = demo::build(demo::SOURCE, demo::DISPLAY).unwrap();
    std::fs::write(path.join("build"), b.manifest()).unwrap();
    (Temp(path), b)
}
fn cli(root: &Temp, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_rpg-record-build"))
        .current_dir(&root.0)
        .args(args)
        .output()
        .unwrap()
}
#[test]
fn build_cli_captures_checks_and_emits_exact_existing_api_artifacts() {
    let (root, b) = fixture();
    let files = ["--file", "display", "--file", "printer"];
    let mut args = vec![
        "response-capture",
        "--program",
        "DEMO/HANDLE",
        "--source",
        "source",
        "--input",
        "Main=DEMO/DISPLAY/FORM",
        "--output",
        "Result=DEMO/REPORT/RESULT",
        "--control",
        "Reply",
        "--row",
        "Line=DEMO/DISPLAY/ROW",
        "--max-rows",
        "4",
    ];
    args.extend(files);
    let out = cli(&root, &args);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.stdout, b.manifest());
    let out = cli(
        &root,
        &[
            "response-check",
            "--manifest",
            "build",
            "--file",
            "display",
            "--file",
            "printer",
        ],
    );
    assert!(out.status.success());
    assert!(
        String::from_utf8(out.stdout)
            .unwrap()
            .contains("RPG-FREE1-RESPONSE1")
    );
    for (part, want) in [
        ("header", b.header("handle").unwrap()),
        ("rust", b.rust_module("handle").unwrap()),
    ] {
        let out = cli(
            &root,
            &[
                "response-emit",
                "--manifest",
                "build",
                "--prefix",
                "handle",
                "--part",
                part,
                "--file",
                "display",
                "--file",
                "printer",
            ],
        );
        assert!(out.status.success());
        assert_eq!(out.stdout, want.as_bytes());
    }
}
#[test]
fn cli_rejects_missing_control_row_pairs_bad_part_and_bad_inputs_without_stdout() {
    let (root, _) = fixture();
    for args in [
        vec![
            "response-capture",
            "--program",
            "DEMO/HANDLE",
            "--source",
            "source",
            "--input",
            "Main=DEMO/DISPLAY/FORM",
            "--output",
            "Result=DEMO/REPORT/RESULT",
            "--row",
            "Line=DEMO/DISPLAY/ROW",
            "--file",
            "display",
        ],
        vec![
            "response-emit",
            "--manifest",
            "build",
            "--prefix",
            "handle",
            "--part",
            "unknown",
            "--file",
            "absent",
        ],
        vec![
            "response-check",
            "--manifest",
            "source",
            "--file",
            "display",
            "--file",
            "printer",
        ],
        vec![
            "response-check",
            "--manifest",
            "build",
            "--manifest",
            "build",
            "--file",
            "display",
        ],
    ] {
        let out = cli(&root, &args);
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
    }
}
