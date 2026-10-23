use l400_source_tools::native_refs::{Index, Language, MAX_OBSERVATION, Resolution, Section, Unit};
use std::{fs, path::PathBuf, process::Command};
fn text(rows: &[&str]) -> String {
    format!(
        "ELF Header:\n  Class: ELF64\n  Data: 2's complement, little endian\n  Type: REL (Relocatable file)\n  Machine: Advanced Micro Devices X86-64\n\nSymbol table '.symtab' contains {} entries:\n Num: Value Size Type Bind Vis Ndx Name\n 0: 0 0x0 NOTYPE LOCAL DEFAULT UND\n{}",
        rows.len() + 1,
        rows.iter()
            .enumerate()
            .map(|(i, r)| format!(" {}: {r}\n", i + 1))
            .collect::<String>()
    )
}
fn unit(label: &str, language: Language, rows: &[&str]) -> Unit {
    Unit::from_readelf(label, language, &text(rows)).unwrap()
}
#[test]
fn external_names_connect_coarse_cross_language_candidates_and_frontier() {
    let cbl = unit(
        "CBL",
        Language::Cobol,
        &[
            "0 0x1 FUNC GLOBAL DEFAULT 1 CALLER",
            "0 0x0 NOTYPE GLOBAL DEFAULT UND bridge",
        ],
    );
    let c = unit(
        "C",
        Language::C,
        &[
            "0 0x1 FUNC GLOBAL DEFAULT 1 bridge",
            "0 0x0 NOTYPE GLOBAL DEFAULT UND ordline_invoke",
        ],
    );
    let rpg = unit(
        "RPG",
        Language::Rpg,
        &[
            "0 0x1 FUNC GLOBAL DEFAULT 1 ordline_invoke",
            "0 0x0 NOTYPE GLOBAL DEFAULT UND runtime_external",
        ],
    );
    let x = Index::new(vec![rpg, c, cbl]).unwrap();
    assert_eq!(
        x.references_to("bridge").next().unwrap().resolution,
        Resolution::UniqueCandidate("C".into())
    );
    assert_eq!(
        x.references_to("ordline_invoke").next().unwrap().resolution,
        Resolution::UniqueCandidate("RPG".into())
    );
    let reach = x.reachable_candidates("CBL").unwrap();
    assert_eq!(reach.units, ["C", "CBL", "RPG"]);
    assert_eq!(reach.frontier.len(), 1);
    assert_eq!(reach.frontier[0].name, "runtime_external");
    assert!(x.listing(None).unwrap().contains("COVERAGE PARTIAL"));
    assert!(x.reachable_candidates("missing").is_err());
}
#[test]
fn names_remain_case_sensitive_and_version_suffixes_are_not_folded() {
    let x = Index::new(vec![
        unit(
            "A",
            Language::C,
            &[
                "0 0x1 FUNC GLOBAL HIDDEN 1 Foo",
                "0 0x1 FUNC GLOBAL DEFAULT 1 versioned@V1",
            ],
        ),
        unit(
            "B",
            Language::Cl,
            &[
                "0 0x0 FUNC GLOBAL DEFAULT UND foo",
                "0 0x0 FUNC GLOBAL DEFAULT UND Foo",
                "0 0x0 FUNC GLOBAL DEFAULT UND versioned@V2",
            ],
        ),
    ])
    .unwrap();
    assert_eq!(
        x.references_to("foo").next().unwrap().resolution,
        Resolution::Missing
    );
    assert_eq!(
        x.references_to("Foo").next().unwrap().resolution,
        Resolution::UniqueCandidate("A".into())
    );
    assert_eq!(
        x.references_to("versioned@V2").next().unwrap().resolution,
        Resolution::Missing
    );
    let listing = x.listing(Some("Foo")).unwrap();
    assert!(listing.contains("HIDDEN"));
    assert!(!listing.contains("\tfoo\t"));
    assert!(x.listing(Some("FOO")).is_err());
}
#[test]
fn duplicate_strong_definitions_never_choose_link_order() {
    let a = unit("A", Language::C, &["0 0x1 FUNC GLOBAL DEFAULT 1 same"]);
    let z = unit("Z", Language::Rpg, &["0 0x1 FUNC GLOBAL DEFAULT 1 same"]);
    let c = unit(
        "Caller",
        Language::Cobol,
        &["0 0x0 NOTYPE GLOBAL DEFAULT UND same"],
    );
    let first = Index::new(vec![a.clone(), z.clone(), c.clone()]).unwrap();
    let second = Index::new(vec![c, z, a]).unwrap();
    assert_eq!(first.listing(None).unwrap(), second.listing(None).unwrap());
    assert_eq!(
        first.references()[0].resolution,
        Resolution::Ambiguous(vec!["A".into(), "Z".into()])
    );
    let r = first.reachable_candidates("Caller").unwrap();
    assert_eq!(r.units, ["Caller"]);
    assert_eq!(r.frontier.len(), 1);
}
#[test]
fn weak_common_unique_and_indirect_symbols_require_explicit_linker_decisions() {
    for row in [
        "0 0x1 FUNC WEAK DEFAULT 1 target",
        "0 0x4 OBJECT GLOBAL DEFAULT COM target",
        "0 0x1 IFUNC GLOBAL DEFAULT 1 target",
        "0 0x1 OBJECT UNIQUE DEFAULT 1 target",
    ] {
        let x = Index::new(vec![
            unit("P", Language::C, &[row]),
            unit(
                "U",
                Language::Cobol,
                &["0 0x0 NOTYPE GLOBAL DEFAULT UND target"],
            ),
        ])
        .unwrap();
        assert_eq!(
            x.references()[0].resolution,
            Resolution::NeedsLinker(vec!["P".into()])
        );
    }
    let x = Index::new(vec![
        unit("P", Language::C, &["0 0x1 FUNC GLOBAL DEFAULT 1 target"]),
        unit(
            "U",
            Language::Rpg,
            &[
                "0 0x0 NOTYPE WEAK DEFAULT UND target",
                "0 0x0 NOTYPE WEAK DEFAULT UND absent",
                "0 0x0 NOTYPE UNIQUE DEFAULT UND exotic",
            ],
        ),
    ])
    .unwrap();
    assert_eq!(
        x.references_to("target").next().unwrap().resolution,
        Resolution::WeakReference(vec!["P".into()])
    );
    assert_eq!(
        x.references_to("absent").next().unwrap().resolution,
        Resolution::WeakReference(vec![])
    );
    assert_eq!(
        x.references_to("exotic").next().unwrap().resolution,
        Resolution::NeedsLinker(vec![])
    );
}
#[test]
fn transitive_candidate_cycles_terminate_without_runtime_claims() {
    let x = Index::new(vec![
        unit(
            "A",
            Language::C,
            &[
                "0 0x1 FUNC GLOBAL DEFAULT 1 a",
                "0 0x0 NOTYPE GLOBAL DEFAULT UND b",
            ],
        ),
        unit(
            "B",
            Language::Rpg,
            &[
                "0 0x1 FUNC GLOBAL DEFAULT 1 b",
                "0 0x0 NOTYPE GLOBAL DEFAULT UND a",
            ],
        ),
    ])
    .unwrap();
    let r = x.reachable_candidates("A").unwrap();
    assert_eq!(r.units, ["A", "B"]);
    assert!(r.frontier.is_empty());
    assert!(
        x.listing(None)
            .unwrap()
            .contains("NOT_ABI_AUTHORITY_OR_LINK_SUCCESS")
    );
}
#[test]
fn class_endian_and_machine_mismatches_refuse_the_entire_scope() {
    for (from, to) in [
        ("ELF64", "ELF32"),
        ("little endian", "big endian"),
        ("Advanced Micro Devices X86-64", "AArch64"),
    ] {
        let other = Unit::from_readelf("B", Language::C, &text(&[]).replace(from, to)).unwrap();
        assert!(Index::new(vec![unit("A", Language::Rpg, &[]), other]).is_err());
    }
}
#[test]
fn stripped_missing_truncated_duplicate_and_reordered_observations_fail() {
    let good = text(&["0 0x1 FUNC GLOBAL DEFAULT 1 foo"]);
    for bad in [
        good.replace("contains 2", "contains 3"),
        good.replace("1: 0", "2: 0"),
        good.replace("1: 0", "0: 0"),
        good.replace(".symtab", ".dynsym"),
        good.replace("Class: ELF64", "Class: ELF64\nClass: ELF64"),
        good.replace("REL (Relocatable file)", "DYN (Shared object file)"),
        good.clone() + "\nELF Header:\n",
        good.clone() + "\ntrailing junk\n",
        good.split("Symbol table").next().unwrap().into(),
    ] {
        assert!(Unit::from_readelf("X", Language::C, &bad).is_err(), "{bad}");
    }
}
#[test]
fn malformed_symbol_values_names_types_and_visibility_are_not_silently_skipped() {
    for row in [
        "x 0x0 FUNC GLOBAL DEFAULT 1 foo",
        "0 1 FUNC GLOBAL DEFAULT 1 foo",
        "0 0x0 FUNC GLOBAL DEFAULT 1 foo with spaces",
        "0 0x0 FUNC GLOBAL DEFAULT 1 [...truncated]",
        "0 0x0 FUNC BAD DEFAULT 1 foo",
        "0 0x0 FUNC GLOBAL BAD 1 foo",
        "0 0x0 FUNC GLOBAL DEFAULT BAD foo",
        "0 0x0 FUNC GLOBAL DEFAULT 1 café",
    ] {
        assert!(
            Unit::from_readelf("X", Language::C, &text(&[row])).is_err(),
            "{row}"
        );
    }
    assert!(
        Unit::from_readelf(
            "X",
            Language::C,
            &text(&[
                "0 0x0 FUNC GLOBAL DEFAULT 1 foo",
                "0 0x0 FUNC GLOBAL DEFAULT UND foo"
            ])
        )
        .is_err()
    );
    assert!(Unit::from_readelf("X", Language::C, &text(&[]).replace("X86-64", "X86\t64")).is_err());
}
#[test]
fn local_names_with_spaces_are_counted_but_never_become_external_refs() {
    let u = unit(
        "X",
        Language::C,
        &[
            "0 0x0 FILE LOCAL DEFAULT ABS source file.c",
            "0 0x1 FUNC GLOBAL DEFAULT 1 foo",
        ],
    );
    assert_eq!(u.local_count(), 2);
    assert_eq!(u.symbols().len(), 1);
    assert_eq!(u.symbols()["foo"].section, Section::Number(1));
    let x = Index::new(vec![u]).unwrap();
    assert!(x.references().is_empty());
    assert!(
        x.listing(None)
            .unwrap()
            .contains("NO_OBSERVED_EXTERNAL_IMPORTS")
    );
}
#[test]
fn observation_unit_and_aggregate_symbol_limits_are_enforced() {
    assert!(Unit::from_readelf("../bad", Language::C, &text(&[])).is_err());
    assert!(Language::parse("automatic").is_err());
    assert!(Unit::from_readelf("X", Language::C, &" ".repeat(MAX_OBSERVATION + 1)).is_err());
    assert!(Index::new(vec![]).is_err());
    assert!(Index::new(vec![unit("X", Language::C, &[]); 33]).is_err());
    assert!(Index::new(vec![unit("X", Language::C, &[]); 2]).is_err());
    let rows = vec!["0 0x0 SECTION LOCAL DEFAULT 1 local"; 32768];
    let big = unit("A", Language::C, &rows);
    let other = Unit::from_readelf("B", Language::C, &text(&rows)).unwrap();
    assert!(Index::new(vec![big, other]).is_err());
}
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("l400-symbol-xref-{n}"));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn file(&self, name: &str, value: &str) -> PathBuf {
        let p = self.0.join(name);
        fs::write(&p, value).unwrap();
        p
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
#[test]
fn cli_matches_real_index_and_exposes_unresolved_root_frontier() {
    let f = Fixture::new();
    let a = f.file("a.txt", &text(&["0 0x1 FUNC GLOBAL DEFAULT 1 foo"]));
    let b = f.file(
        "b.txt",
        &text(&[
            "0 0x0 NOTYPE GLOBAL DEFAULT UND foo",
            "0 0x0 NOTYPE GLOBAL DEFAULT UND missing",
        ]),
    );
    let out = Command::new(env!("CARGO_BIN_EXE_native-xref"))
        .args(["--unit", "A", "c"])
        .arg(a)
        .args(["--unit", "B", "cobol"])
        .arg(b)
        .args(["--root", "B", "--symbol", "foo"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let out = String::from_utf8(out.stdout).unwrap();
    assert!(out.contains("UniqueCandidate(\"A\")"));
    assert!(out.contains("REACHABLE\tB\tA,B"));
    assert!(out.contains("FRONTIER\tB\tmissing\tMissing"));
    assert!(out.contains("COVERAGE PARTIAL"));
}
#[test]
fn cli_bad_inputs_unknown_roots_or_symbols_emit_no_partial_stdout() {
    let f = Fixture::new();
    let valid = f.file("valid.txt", &text(&[]));
    let bad = f.file("bad.txt", "not a table");
    for suffix in [
        vec!["--symbol", "absent"],
        vec!["--root", "absent"],
        vec!["--unknown"],
        vec!["--symbol", "x", "--symbol", "x"],
    ] {
        let r = Command::new(env!("CARGO_BIN_EXE_native-xref"))
            .args(["--unit", "A", "c"])
            .arg(&valid)
            .args(suffix)
            .output()
            .unwrap();
        assert!(!r.status.success());
        assert!(r.stdout.is_empty());
    }
    let r = Command::new(env!("CARGO_BIN_EXE_native-xref"))
        .args(["--unit", "A", "c"])
        .arg(valid)
        .args(["--unit", "B", "rpg"])
        .arg(bad)
        .output()
        .unwrap();
    assert!(!r.status.success());
    assert!(r.stdout.is_empty());
}

#[test]
fn root_frontier_obeys_the_report_budget_before_any_stdout() {
    let f = Fixture::new();
    let rows = (0..1650)
        .map(|i| {
            format!(
                "0 0x0 NOTYPE GLOBAL DEFAULT UND s{i:04}{}",
                "x".repeat(1010)
            )
        })
        .collect::<Vec<_>>();
    let observation = text(&rows.iter().map(String::as_str).collect::<Vec<_>>());
    assert!(observation.len() < MAX_OBSERVATION);
    let path = f.file("large.txt", &observation);
    let args = ["A", "B", "C", "D"]
        .into_iter()
        .flat_map(|label| {
            [
                "--unit".into(),
                label.into(),
                "c".into(),
                path.as_os_str().to_owned(),
            ]
        })
        .collect::<Vec<std::ffi::OsString>>();
    let base = Command::new(env!("CARGO_BIN_EXE_native-xref"))
        .args(&args)
        .output()
        .unwrap();
    assert!(base.status.success());
    assert!(base.stdout.len() < l400_source_tools::native_refs::MAX_REPORT);
    let root = Command::new(env!("CARGO_BIN_EXE_native-xref"))
        .args(&args)
        .args(["--root", "A"])
        .output()
        .unwrap();
    assert!(!root.status.success());
    assert!(root.stdout.is_empty());
    assert!(
        String::from_utf8(root.stderr)
            .unwrap()
            .contains("exceeds 8MiB")
    );
}
