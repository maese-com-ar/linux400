use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use l400_source_tools::{
    build::{Content, Receipt, Revision, Role, SourceGroup},
    multifile::{Action, Availability, Identity, Kind, References},
};
use ratatui_core::{buffer::Buffer, layout::Rect, widgets::Widget};
use std::{fs, path::PathBuf, process::Command};
struct Files(Vec<(String, Role, Vec<u8>)>);
impl Files {
    fn new() -> Self {
        Self(vec![
 ("SRC".into(),Role::Source,b"int caller(void) {\n\treturn foreign();\n}\n".to_vec()),
 ("HDR".into(),Role::Dependency,b"extern int foreign(void);\n".to_vec()),
 ("OBJ".into(),Role::Artifact,b"synthetic unit-test artifact, not native execution".to_vec()),
 ("AUX".into(),Role::Observation,b"/* compiled from: . */\n/* api.h:1:NC */ extern int foreign (void);\n/* caller.c:1:NF */ extern int caller (void); /* () */\n".to_vec()),
 ("CI".into(),Role::Observation,b"graph: { title: \"caller.c\"\nnode: { title: \"caller\" label: \"caller\\ncaller.c:1:5\" }\nnode: { title: \"foreign\" label: \"foreign\\napi.h:1:12\" shape : ellipse }\nedge: { sourcename: \"caller\" targetname: \"foreign\" label: \"caller.c:2:9\" }\n}\n".to_vec())])
    }
    fn contents(&self) -> Vec<Content<'_>> {
        self.0
            .iter()
            .map(|(id, role, b)| Content {
                id,
                role: *role,
                bytes: b,
            })
            .collect()
    }
    fn receipt(&self) -> Receipt {
        Receipt::capture(
            "BUILD",
            "GCC14.2 O0 fixture",
            &self.contents(),
            &[
                ("caller.c".into(), "SRC".into()),
                ("api.h".into(), "HDR".into()),
            ],
            &[SourceGroup {
                unit: "C".into(),
                aux: "AUX".into(),
                graph: "CI".into(),
            }],
        )
        .unwrap()
    }
    fn change(&mut self, id: &str) {
        let bytes = &mut self.0.iter_mut().find(|(n, _, _)| n == id).unwrap().2;
        bytes[0] ^= 1;
    }
}
fn view(f: &Files) -> References {
    let contents = f.contents();
    let r = f.receipt();
    let verified = r.verify(&contents).unwrap();
    References::new(&verified).unwrap()
}
fn select(v: &mut References, kind: Kind, symbol: &str) {
    let n = v
        .entries()
        .position(|e| e.kind == kind && e.symbol == symbol)
        .unwrap();
    v.select(n).unwrap();
}
fn key(v: &mut References, c: KeyCode, f: &Files) -> Action {
    v.handle(KeyEvent::from(c), &f.contents())
}
#[test]
fn thin_receipt_is_canonical_order_independent_and_roundtrips() {
    let f = Files::new();
    let a = f.receipt();
    let mut b = f.contents();
    b.reverse();
    let r = Receipt::capture(
        "BUILD",
        "GCC14.2 O0 fixture",
        &b,
        &[
            ("api.h".into(), "HDR".into()),
            ("caller.c".into(), "SRC".into()),
        ],
        &[SourceGroup {
            unit: "C".into(),
            aux: "AUX".into(),
            graph: "CI".into(),
        }],
    )
    .unwrap();
    assert_eq!(r, a);
    assert_eq!(a.revision(), r.revision());
    assert_eq!(Receipt::from_manifest(&a.manifest()).unwrap(), a);
    assert!(!a.manifest().contains("synthetic unit-test artifact"));
    assert_eq!(
        Revision::of(b"abc").hex(),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}
#[test]
fn every_role_is_bound_and_same_length_changes_are_rejected() {
    let f = Files::new();
    let receipt = f.receipt();
    for id in ["SRC", "HDR", "OBJ", "AUX", "CI"] {
        let mut changed = Files::new();
        changed.change(id);
        assert!(
            receipt
                .verify(&changed.contents())
                .unwrap_err_text()
                .contains(id)
        );
        assert_ne!(receipt.revision(), changed.receipt().revision());
    }
}
trait ErrorText {
    fn unwrap_err_text(self) -> String;
}
impl<T> ErrorText for Result<T, l400_source_tools::native_refs::Error> {
    fn unwrap_err_text(self) -> String {
        match self {
            Err(e) => e.to_string(),
            Ok(_) => panic!("Expected error"),
        }
    }
}
#[test]
fn complete_current_set_is_required_without_duplicate_or_wrong_roles() {
    let f = Files::new();
    let r = f.receipt();
    let all = f.contents();
    assert!(r.verify(&all[1..]).is_err());
    let mut extra = all.clone();
    extra.push(Content {
        id: "EXTRA",
        role: Role::Source,
        bytes: b"x",
    });
    assert!(r.verify(&extra).is_err());
    let mut duplicate = all.clone();
    duplicate.push(all[0]);
    assert!(r.verify(&duplicate).is_err());
    let mut wrong = all.clone();
    wrong[0].role = Role::Generated;
    assert!(r.verify(&wrong).is_err());
}
#[test]
fn receipt_rejects_noncanonical_truncated_and_invalid_metadata() {
    let r = Files::new().receipt();
    let m = r.manifest();
    for bad in [
        m.trim_end().into(),
        m.clone() + "trailing\n",
        m.replace("L400BUILD1", "L400BUILD2"),
        m.replace("FILE SOURCE SRC", "FILE UNKNOWN SRC"),
        m.replace("NAME BUILD", "NAME ../BUILD"),
        m.replace("ALIAS HDR 5\napi.h", "ALIAS OBJ 5\napi.h"),
        m.replace("UNIT C AUX CI", "UNIT C OBJ CI"),
        m.replace("UNIT C AUX CI", "UNIT C AUX AUX"),
        m.replace("NAME BUILD", "NAME BUILD\nNAME BUILD"),
        m.replace(
            &format!("FILE ARTIFACT OBJ {}", r.files()["OBJ"].bytes),
            "FILE ARTIFACT OBJ 999999999",
        ),
    ] {
        assert!(Receipt::from_manifest(&bad).is_err(), "{bad}");
    }
    let hash = r.files()["OBJ"].revision.hex();
    assert!(Receipt::from_manifest(&m.replace(&hash, &hash.to_uppercase())).is_err());
}
#[test]
fn names_aliases_groups_and_resource_bounds_are_validated() {
    let f = Files::new();
    let c = f.contents();
    assert!(
        Receipt::capture(
            "B",
            "T",
            &c,
            &[
                ("api.h".into(), "HDR".into()),
                ("api.h".into(), "SRC".into())
            ],
            &[]
        )
        .is_err()
    );
    assert!(Receipt::capture("B", "T", &c, &[("artifact".into(), "OBJ".into())], &[]).is_err());
    assert!(
        Receipt::capture(
            "B",
            "T",
            &c,
            &[],
            &[SourceGroup {
                unit: "C".into(),
                aux: "AUX".into(),
                graph: "MISSING".into()
            }]
        )
        .is_err()
    );
    assert!(Receipt::capture("B", "T", &c[..2], &[], &[]).is_err());
    let large = vec![b'x'; 2 * 1024 * 1024 + 1];
    assert!(
        Receipt::capture(
            "B",
            "T",
            &[
                Content {
                    id: "SRC",
                    role: Role::Source,
                    bytes: &large
                },
                c[2]
            ],
            &[],
            &[]
        )
        .is_err()
    );
}
#[test]
fn source_and_header_navigation_and_back_use_sealed_byte_coordinates() {
    let f = Files::new();
    let mut v = view(&f);
    select(&mut v, Kind::Call, "foreign");
    let call = v.locate(&f.contents()).unwrap();
    assert_eq!(
        (&call.file, call.row, call.column, call.byte_offset),
        (&"SRC".to_string(), 1, 8, 27)
    );
    assert!(v.open(&call).unwrap()[call.byte_offset..].starts_with("foreign"));
    select(&mut v, Kind::Target, "foreign");
    let header = v.locate(&f.contents()).unwrap();
    assert_eq!(
        (&header.file, header.row, header.column),
        (&"HDR".to_string(), 0, 11)
    );
    assert!(v.open(&header).unwrap()[header.byte_offset..].starts_with("foreign"));
    assert_eq!(v.back(&f.contents()).unwrap(), call);
    assert_eq!(f.0[0].2, b"int caller(void) {\n\treturn foreign();\n}\n");
}
#[test]
fn line_only_declarations_are_not_claimed_as_exact_tokens() {
    let f = Files::new();
    let mut v = view(&f);
    select(&mut v, Kind::Declaration, "foreign");
    assert!(v.selected().unwrap().line_only);
    let target = v.locate(&f.contents()).unwrap();
    assert_eq!((target.row, target.column), (0, 0));
    assert!(v.open(&target).unwrap().starts_with("extern"));
}
#[test]
fn stale_source_dependency_observation_or_artifact_blocks_jump_and_history() {
    let f = Files::new();
    let mut v = view(&f);
    select(&mut v, Kind::Call, "foreign");
    v.locate(&f.contents()).unwrap();
    select(&mut v, Kind::Target, "foreign");
    let current = v.locate(&f.contents()).unwrap();
    for id in ["SRC", "HDR", "OBJ", "AUX"] {
        let mut changed = Files::new();
        changed.change(id);
        assert!(v.locate(&changed.contents()).is_err());
        assert!(v.back(&changed.contents()).is_err());
        assert_eq!(v.open(&current).unwrap(), "extern int foreign(void);\n");
    }
    let action = key(&mut v, KeyCode::Enter, &f);
    assert!(matches!(action, Action::Locate(_)));
}
#[test]
fn unmapped_or_out_of_range_locations_remain_visible_but_never_opened() {
    let mut f = Files::new();
    f.0[4].2 = String::from_utf8(f.0[4].2.clone())
        .unwrap()
        .replace("api.h:1:12", "not-provided.h:1:12")
        .replace("caller.c:2:9", "caller.c:900:9")
        .into_bytes();
    let mut v = view(&f);
    select(&mut v, Kind::Target, "foreign");
    assert_eq!(v.selected().unwrap().availability, Availability::Unmapped);
    assert!(v.locate(&f.contents()).is_err());
    select(&mut v, Kind::Call, "foreign");
    assert_eq!(
        v.selected().unwrap().availability,
        Availability::InvalidPosition
    );
    assert!(v.locate(&f.contents()).is_err());
}
#[test]
fn crlf_and_tabs_keep_byte_offsets_and_forged_targets_are_rejected() {
    let mut f = Files::new();
    f.0[0].2 = b"int caller(void) {\r\n\treturn foreign();\r\n}\r\n".to_vec();
    let mut v = view(&f);
    select(&mut v, Kind::Call, "foreign");
    let mut t = v.locate(&f.contents()).unwrap();
    assert_eq!((t.row, t.column, t.byte_offset), (1, 8, 28));
    assert!(v.open(&t).unwrap()[t.byte_offset..].starts_with("foreign"));
    t.row = usize::MAX;
    assert!(v.open(&t).is_none());
    t.row = 1;
    t.build = Revision::of(b"other build");
    assert!(v.open(&t).is_none());
}
#[test]
fn filters_preserve_selection_and_do_not_combine_local_names_between_units() {
    let mut f = Files::new();
    f.0[3].2 = String::from_utf8(f.0[3].2.clone())
        .unwrap()
        .replace("extern int foreign", "static int foreign")
        .into_bytes();
    f.0[4].2 = String::from_utf8(f.0[4].2.clone())
        .unwrap()
        .replace(" shape : ellipse", "")
        .into_bytes();
    let receipt = Receipt::capture(
        "B",
        "T",
        &f.contents(),
        &[
            ("caller.c".into(), "SRC".into()),
            ("api.h".into(), "HDR".into()),
        ],
        &[
            SourceGroup {
                unit: "C".into(),
                aux: "AUX".into(),
                graph: "CI".into(),
            },
            SourceGroup {
                unit: "D".into(),
                aux: "AUX".into(),
                graph: "CI".into(),
            },
        ],
    )
    .unwrap();
    let c = f.contents();
    let b = receipt.verify(&c).unwrap();
    let mut v = References::new(&b).unwrap();
    select(&mut v, Kind::Call, "foreign");
    let selected = v.selected().unwrap().clone();
    key(&mut v, KeyCode::Tab, &f);
    assert_eq!(v.selected(), Some(&selected));
    assert!(
        v.entries()
            .all(|e| e.unit == "C" && matches!(e.identity, Identity::Local { .. }))
    );
    key(&mut v, KeyCode::Tab, &f);
    assert_eq!(v.selected(), Some(&selected));
}
#[test]
fn widget_pages_clamps_and_clips_without_mutating_build_or_source() {
    let f = Files::new();
    let mut v = view(&f);
    let mut b = Buffer::empty(Rect::new(0, 0, 90, 20));
    for c in &mut b.content {
        c.set_symbol(".");
    }
    (&mut v).render(Rect::new(2, 2, 60, 10), &mut b);
    assert_eq!(b[(0, 0)].symbol(), ".");
    assert_eq!(b[(89, 19)].symbol(), ".");
    let entries = v.entries().cloned().collect::<Vec<_>>();
    key(&mut v, KeyCode::PageDown, &f);
    assert_eq!(v.selected(), entries.get(3));
    key(&mut v, KeyCode::End, &f);
    key(&mut v, KeyCode::Down, &f);
    assert_eq!(v.selected(), entries.last());
    key(&mut v, KeyCode::Home, &f);
    assert_eq!(v.selected(), entries.first());
    let released = KeyEvent {
        code: KeyCode::Down,
        modifiers: KeyModifiers::NONE,
        kind: KeyEventKind::Release,
        state: crossterm::event::KeyEventState::NONE,
    };
    assert_eq!(v.handle(released, &f.contents()), Action::Continue);
    assert_eq!(v.selected(), entries.first());
    (&mut v).render(Rect::new(0, 0, 20, 3), &mut b);
    assert_eq!(key(&mut v, KeyCode::F(12), &f), Action::Cancel);
}
#[test]
fn invalid_snapshot_text_and_aggregate_line_budget_are_rejected() {
    for bytes in [
        b"bad\x1btext".to_vec(),
        b"bad\rtext".to_vec(),
        vec![b'\n'; 65537],
    ] {
        let mut f = Files::new();
        f.0[0].2 = bytes;
        let c = f.contents();
        let r = f.receipt();
        let verified = r.verify(&c).unwrap();
        assert!(References::new(&verified).is_err());
    }
}
#[test]
fn record_build_source_dependencies_and_generated_contracts_are_reused() {
    use l400_format_file::{Catalog, CompiledFile, FileName, Kind as FormatKind};
    use l400_rpg_frontend::record_build::{Binding, RecordBuild};
    let source = include_str!("../../rpg_frontend/examples/line_amount.rpgle");
    let d = CompiledFile::compile(
        FileName::new("ORDAPP", "ORDDSP").unwrap(),
        FormatKind::Display,
        include_str!("../../examples/order_entry_memory/display.dds"),
    )
    .unwrap();
    let p = CompiledFile::compile(
        FileName::new("ORDAPP", "ORDPRT").unwrap(),
        FormatKind::Printer,
        include_str!("../../examples/order_entry_memory/report.dds"),
    )
    .unwrap();
    let input = Binding {
        structure: "Item".into(),
        reference: d.reference("ITEM").unwrap(),
    };
    let output = Binding {
        structure: "Detail".into(),
        reference: p.reference("DETAIL").unwrap(),
    };
    let dm = d.manifest();
    let pm = p.manifest();
    let catalog = Catalog::new([d, p]).unwrap();
    let build = RecordBuild::compile(
        FileName::new("ORDAPP", "ORDLINE").unwrap(),
        source,
        input,
        output,
        &catalog,
    )
    .unwrap();
    let contract = build.manifest();
    let loaded = RecordBuild::from_manifest(&contract, &catalog).unwrap();
    let header = loaded.header("ordline").unwrap();
    let module = loaded.rust_module("ordline").unwrap();
    let files = [
        Content {
            id: "RPG",
            role: Role::Source,
            bytes: loaded.source().as_bytes(),
        },
        Content {
            id: "DSP",
            role: Role::Dependency,
            bytes: &dm,
        },
        Content {
            id: "PRT",
            role: Role::Dependency,
            bytes: &pm,
        },
        Content {
            id: "CONTRACT",
            role: Role::Dependency,
            bytes: &contract,
        },
        Content {
            id: "HEADER",
            role: Role::Generated,
            bytes: header.as_bytes(),
        },
        Content {
            id: "MODULE",
            role: Role::Generated,
            bytes: module.as_bytes(),
        },
        Content {
            id: "TESTOBJ",
            role: Role::Artifact,
            bytes: b"synthetic artifact; compile qualification is separate",
        },
    ];
    let receipt =
        Receipt::capture("ORDLINE", "RecordBuild existing contract", &files, &[], &[]).unwrap();
    assert!(receipt.verify(&files).is_ok());
    let mut wrong = files;
    wrong[4].bytes = b"stale header";
    assert!(receipt.verify(&wrong).is_err());
}
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "l400-build-nav-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
#[test]
fn cli_capture_verify_list_locate_and_changed_output_no_partial_stdout() {
    let f = Files::new();
    let t = Temp::new();
    let exe = env!("CARGO_BIN_EXE_build-references");
    let mut args = vec![
        "capture".to_string(),
        "--name".into(),
        "B".into(),
        "--tool".into(),
        "GCC14.2".into(),
    ];
    for (id, role, bytes) in &f.0 {
        let path = t.0.join(id);
        fs::write(&path, bytes).unwrap();
        args.extend([
            if matches!(role, Role::Source | Role::Dependency) {
                "--input"
            } else {
                "--output"
            }
            .into(),
            role.name().to_ascii_lowercase(),
            id.clone(),
            path.to_str().unwrap().into(),
        ]);
    }
    args.extend([
        "--alias".into(),
        "SRC".into(),
        "caller.c".into(),
        "--alias".into(),
        "HDR".into(),
        "api.h".into(),
        "--source".into(),
        "C".into(),
        "AUX".into(),
        "CI".into(),
    ]);
    let capture = Command::new(exe).args(&args).output().unwrap();
    assert!(
        capture.status.success(),
        "{}",
        String::from_utf8_lossy(&capture.stderr)
    );
    let path = t.0.join("build.receipt");
    fs::write(&path, &capture.stdout).unwrap();
    let mut current = vec!["--receipt".to_string(), path.to_str().unwrap().into()];
    for (id, _, _) in &f.0 {
        current.extend([
            "--file".into(),
            id.clone(),
            t.0.join(id).to_str().unwrap().into(),
        ]);
    }
    for cmd in ["verify", "list"] {
        let out = Command::new(exe).arg(cmd).args(&current).output().unwrap();
        assert!(out.status.success());
    }
    let listed = Command::new(exe)
        .arg("list")
        .args(&current)
        .output()
        .unwrap();
    let listing = String::from_utf8(listed.stdout).unwrap();
    let row = listing
        .lines()
        .find(|l| l.contains("\tCall\tforeign\t"))
        .unwrap()
        .split('\t')
        .nth(1)
        .unwrap();
    let out = Command::new(exe)
        .arg("locate")
        .args(&current)
        .args(["--row", row])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(
        String::from_utf8(out.stdout)
            .unwrap()
            .starts_with("LOCATE\tSRC\t")
    );
    fs::write(t.0.join("OBJ"), b"changed artifact").unwrap();
    let bad = Command::new(exe)
        .arg("locate")
        .args(&current)
        .args(["--row", row])
        .output()
        .unwrap();
    assert!(!bad.status.success());
    assert!(bad.stdout.is_empty());
    assert!(String::from_utf8(bad.stderr).unwrap().contains("OBJ"));
}

#[test]
fn defined_external_function_keeps_the_same_identity_as_its_declaration() {
    let f = Files::new();
    let mut v = view(&f);
    select(&mut v, Kind::Target, "caller");
    let selected = v.selected().unwrap().clone();
    key(&mut v, KeyCode::Tab, &f);
    assert_eq!(v.entries().count(), 2);
    assert!(
        v.entries()
            .all(|e| matches!(&e.identity,Identity::External(n) if n=="caller"))
    );
    assert_eq!(v.selected(), Some(&selected));
}

#[test]
fn repeated_source_groups_still_obey_the_aggregate_analysis_budget() {
    let mut f = Files::new();
    f.0[3].2.extend(vec![b' '; 1024 * 1024]);
    let groups = (0..9)
        .map(|n| SourceGroup {
            unit: format!("C{n}"),
            aux: "AUX".into(),
            graph: "CI".into(),
        })
        .collect::<Vec<_>>();
    let current = f.contents();
    let receipt = Receipt::capture("B", "T", &current, &[], &groups).unwrap();
    let build = receipt.verify(&current).unwrap();
    assert!(build.source_units().unwrap_err_text().contains("8MiB"));
}
