use l400_source_tools::{native_refs as n, source_refs as s};
use std::{fs, process::Command};
fn aux(form: &str, prototype: &str) -> String {
    format!(
        "/* compiled from: . */\n/* api.h:2:{form} */ {prototype}\n/* caller.c:5:NF */ extern int caller (void); /* () */\n"
    )
}
fn graph() -> String {
    "graph: { title: \"caller.c\"\nnode: { title: \"caller\" label: \"caller\\ncaller.c:5:5\" }\nnode: { title: \"foreign\" label: \"foreign\\napi.h:2:12\" shape : ellipse }\nedge: { sourcename: \"caller\" targetname: \"foreign\" label: \"caller.c:6:12\" }\n}\n".into()
}
fn readelf(rows: &str) -> String {
    format!(
        "ELF Header:\nClass: ELF64\nData: 2's complement, little endian\nType: REL (Relocatable file)\nMachine: AArch64\nSymbol table '.symtab' contains 2 entries:\nNum: Value Size Type Bind Vis Ndx Name\n0: 0 0x0 NOTYPE LOCAL DEFAULT UND\n1: {rows}\n"
    )
}
fn native() -> n::Index {
    n::Index::new(vec![
        n::Unit::from_readelf(
            "C",
            n::Language::C,
            &readelf("0 0x0 NOTYPE GLOBAL DEFAULT UND foreign"),
        )
        .unwrap(),
        n::Unit::from_readelf(
            "RPG",
            n::Language::Rpg,
            &readelf("0 0x1 FUNC GLOBAL DEFAULT 1 foreign"),
        )
        .unwrap(),
    ])
    .unwrap()
}
fn unit() -> s::Unit {
    s::Unit::from_gcc(
        "C",
        &aux("NC", "extern int foreign (const char *, unsigned int);"),
        &graph(),
    )
    .unwrap()
}
#[test]
fn gcc_stack_guard_remains_visible_without_making_up_a_source_position() {
    let graph = graph()
        .replace("foreign", "__stack_chk_fail")
        .replace("api.h:2:12", "<built-in>")
        .replace(" label: \"caller.c:6:12\"", "");
    let aux = aux("NC", "extern int foreign (void);");
    let unit = s::Unit::from_gcc("C", &aux, &graph).unwrap();
    assert!(unit.nodes()["__stack_chk_fail"].location.is_none());
    assert!(unit.calls().is_empty());
    for filter in [None, Some("__stack_chk_fail"), Some("foreign")] {
        let mut out = String::new();
        s::append_listing(&native(), std::slice::from_ref(&unit), filter, &mut out).unwrap();
        assert_eq!(
            out.contains("BUILTIN_CALL\tC\tcaller\t__stack_chk_fail\tNO_SOURCE_POSITION"),
            filter != Some("foreign")
        );
        assert!(!out.contains("CALLSITE\t") && !out.contains("TARGET\t"));
    }
}

#[test]
fn missing_locations_require_an_explicit_external_builtin_not_an_ordinary_edge() {
    let aux = aux("NC", "extern int foreign (void);");
    let unlabeled = graph().replace(" label: \"caller.c:6:12\"", "");
    let builtin = unlabeled.replace("api.h:2:12", "<built-in>");
    for bad in [
        unlabeled.clone(),
        unlabeled.replace("api.h:2:12", "<unknown>"),
        unlabeled
            .replace("foreign\\napi.h:2:12", "Indirect Call Placeholder")
            .replace("foreign", "__indirect_call"),
        builtin.replace("shape : ellipse", ""),
        builtin.replace("foreign\\n", "different\\n"),
        builtin.replace("sourcename: \"caller\"", "sourcename: \"missing\""),
        builtin.replace("sourcename: \"caller\"", "sourcename: \"foreign\""),
        builtin.replace("targetname: \"foreign\"", "targetname: \"missing\""),
        builtin.replace(
            "targetname: \"foreign\"",
            "targetname: \"foreign\" label: \"a:1:0\"",
        ),
    ] {
        assert!(s::Unit::from_gcc("C", &aux, &bad).is_err(), "{bad}");
    }
}

#[test]
fn source_site_and_header_prototype_join_existing_native_candidates() {
    let u = unit();
    assert_eq!(u.calls()[0].location.line, 6);
    assert_eq!(u.calls()[0].location.column, 12);
    assert_eq!(
        u.nodes()["foreign"].location.as_ref().unwrap().file,
        "api.h"
    );
    let mut out = native().listing(None).unwrap();
    s::append_listing(&native(), &[u], None, &mut out).unwrap();
    assert!(out.contains("PROTOTYPE\tC\tforeign\tapi.h\t2\tNC\tEXTERNAL\textern int foreign (const char *, unsigned int);"));
    assert!(
        out.contains("CALLSITE\tC\tcaller\tcaller.c\t6\t12\tforeign\tUniqueCandidate(\"RPG\")")
    );
    assert!(out.contains("NOT_SOURCE_PROVENANCE_OR_ABI"));
}
#[test]
fn old_and_implicit_prototypes_stay_distinct_from_typed_declarations() {
    for form in ["OC", "IC", "NC"] {
        let u = s::Unit::from_gcc("C", &aux(form, "extern int foreign (/* ??? */);"), &graph())
            .unwrap();
        assert_eq!(u.declarations()[0].form, form.chars().next().unwrap());
        let mut out = String::new();
        s::append_listing(&native(), &[u], None, &mut out).unwrap();
        assert!(out.contains(form));
        assert!(out.contains("/* ??? */"));
    }
}
#[test]
fn different_compiler_prototype_texts_are_preserved_without_abi_equivalence() {
    let mut a = aux("NC", "extern int foreign (int);");
    a.push_str("/* other.h:9:NC */ extern int foreign (float);\n");
    let u = s::Unit::from_gcc("C", &a, &graph()).unwrap();
    let mut out = String::new();
    s::append_listing(&native(), &[u], None, &mut out).unwrap();
    assert!(out.contains("foreign (int);"));
    assert!(out.contains("foreign (float);"));
    assert!(out.contains("declarations=2"));
}
#[test]
fn local_compiler_nodes_never_resolve_by_external_name() {
    let g = graph()
        .replace("title: \"foreign\"", "title: \"caller.c:foreign\"")
        .replace(
            "targetname: \"foreign\"",
            "targetname: \"caller.c:foreign\"",
        )
        .replace(" shape : ellipse", "");
    let u = s::Unit::from_gcc(
        "C",
        &aux("NF", "static int foreign (int x); /* (x) int x; */"),
        &g,
    )
    .unwrap();
    let mut out = String::new();
    s::append_listing(&native(), &[u], None, &mut out).unwrap();
    assert!(out.contains("LOCAL_COMPILER_NODE"));
    assert!(!out.contains("UniqueCandidate"));
    assert!(out.contains("declarations=1"));
}
#[test]
fn indirect_calls_and_compiler_only_edges_are_not_fabricated_object_imports() {
    let g = graph()
        .replace(
            "\"foreign\" label: \"foreign\\napi.h:2:12\"",
            "\"__indirect_call\" label: \"Indirect Call Placeholder\"",
        )
        .replace("targetname: \"foreign\"", "targetname: \"__indirect_call\"");
    let u = s::Unit::from_gcc("C", &aux("NC", "extern int foreign (void);"), &g).unwrap();
    let mut out = String::new();
    s::append_listing(&native(), &[u], None, &mut out).unwrap();
    assert!(out.contains("INDIRECT_UNRESOLVED"));
    assert!(!out.contains("UniqueCandidate"));
    let g = graph().replace("foreign", "builtin");
    let u = s::Unit::from_gcc("C", &aux("NC", "extern int builtin (void);"), &g).unwrap();
    let mut out = String::new();
    s::append_listing(&native(), &[u], None, &mut out).unwrap();
    assert!(out.contains("NOT_OBSERVED_AS_NATIVE_IMPORT"));
}
#[test]
fn complex_declarators_remain_visible_and_unmapped() {
    let a = aux("NC", "extern int (*factory (void)) (int);");
    let u = s::Unit::from_gcc("C", &a, &graph()).unwrap();
    assert!(u.declarations()[0].name.is_none());
    let mut out = String::new();
    s::append_listing(&native(), &[u], None, &mut out).unwrap();
    assert!(out.contains("*OPAQUE"));
    assert!(out.contains("(*factory (void)) (int)"));
}
#[test]
fn pointer_returns_and_callback_parameter_types_keep_the_exact_prototype() {
    let a = aux("NC", "extern const char *foreign (int (*callback) (int));");
    let u = s::Unit::from_gcc("C", &a, &graph()).unwrap();
    assert_eq!(u.declarations()[0].name.as_deref(), Some("foreign"));
    let mut out = String::new();
    s::append_listing(&native(), &[u], None, &mut out).unwrap();
    assert!(out.contains("extern const char *foreign (int (*callback) (int));"));
    assert!(out.contains("declarations=1"));
}
#[test]
fn malformed_aux_inputs_do_not_turn_into_no_references() {
    let a = aux("NC", "extern int foreign (int);");
    for bad in [
        a.replace("NC", "XX"),
        a.replace("api.h:2", "api.h:0"),
        a.replace("/* compiled from: . */", ""),
        a.replace("extern int foreign (int);", "extern int foreign (int)"),
        a.replace("extern int foreign", "global int foreign"),
        a.clone() + "trailing junk\n",
        a.replace("api.h", "api\th"),
        a.replace("foreign (int);", "foreign (int); garbage"),
    ] {
        assert!(s::Unit::from_gcc("C", &bad, &graph()).is_err(), "{bad}");
    }
}
#[test]
fn malformed_truncated_or_dangling_graphs_are_rejected_atomically() {
    let a = aux("NC", "extern int foreign (int);");
    let g = graph();
    for bad in [
        g.trim_end().trim_end_matches('}').into(),
        g.replace("targetname: \"foreign\"", "targetname: \"missing\""),
        g.replace(
            "node: { title: \"caller\" label:",
            "node: { title: \"foreign\" label:",
        ),
        g.replace("caller.c:6:12", "caller.c:6:0"),
        g.replace("api.h:2:12", "api.h:0:12"),
        g.replace("shape : ellipse", "shape : box"),
        g.replace("api.h", "api\\th"),
        g.clone() + &g,
        g.replace("sourcename: \"caller\"", "sourcename: \"foreign\""),
    ] {
        assert!(s::Unit::from_gcc("C", &a, &bad).is_err(), "{bad}");
    }
}
#[test]
fn quoted_paths_colons_and_backslashes_are_data_not_inferred_paths() {
    let g = graph().replace("caller.c", "C:\\\\source\\\"name.c");
    let u = s::Unit::from_gcc("C", &aux("NC", "extern int foreign (void);"), &g).unwrap();
    assert_eq!(u.calls()[0].location.file, "C:\\source\"name.c");
}
#[test]
fn source_scope_and_input_report_budgets_are_enforced() {
    let a = aux("NC", "extern int foreign (int);");
    assert!(s::Unit::from_gcc("../C", &a, &graph()).is_err());
    assert!(s::Unit::from_gcc("C", &" ".repeat(n::MAX_OBSERVATION + 1), &graph()).is_err());
    for units in [
        vec![s::Unit::from_gcc("UNKNOWN", &a, &graph()).unwrap()],
        vec![unit(), unit()],
        vec![unit(); 33],
    ] {
        assert!(s::append_listing(&native(), &units, None, &mut String::new()).is_err());
    }
    let mut out = "x".repeat(n::MAX_REPORT - 1);
    assert!(s::append_listing(&native(), &[unit()], None, &mut out).is_err());
    let mut out = "original\n".to_owned();
    s::append_listing(&native(), &[], None, &mut out).unwrap();
    assert_eq!(out, "original\n");
}
struct Fixture(std::path::PathBuf);
impl Fixture {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "l400-source-prototype-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn put(&self, n: &str, s: &str) -> std::path::PathBuf {
        let p = self.0.join(n);
        fs::write(&p, s).unwrap();
        p
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
#[test]
fn cli_source_join_is_explicit_and_bad_observations_emit_no_stdout() {
    let f = Fixture::new();
    let a = f.put("c.aux", &aux("NC", "extern int foreign (int);"));
    let g = f.put("c.ci", &graph());
    let n = f.put(
        "c.readelf",
        &readelf("0 0x0 NOTYPE GLOBAL DEFAULT UND foreign"),
    );
    let args = [
        "--source".as_ref(),
        "C".as_ref(),
        a.as_os_str(),
        g.as_os_str(),
        "--unit".as_ref(),
        "C".as_ref(),
        "c".as_ref(),
        n.as_os_str(),
        "--symbol".as_ref(),
        "foreign".as_ref(),
    ];
    let good = Command::new(env!("CARGO_BIN_EXE_native-xref"))
        .args(args)
        .output()
        .unwrap();
    assert!(
        good.status.success(),
        "{}",
        String::from_utf8_lossy(&good.stderr)
    );
    let out = String::from_utf8(good.stdout).unwrap();
    assert!(out.contains("CALLSITE\tC\tcaller\tcaller.c\t6\t12\tforeign\tMissing"));
    assert!(!out.contains("PROTOTYPE\tC\tcaller"));
    fs::write(&g, "not a graph").unwrap();
    let bad = Command::new(env!("CARGO_BIN_EXE_native-xref"))
        .args(args)
        .output()
        .unwrap();
    assert!(!bad.status.success());
    assert!(bad.stdout.is_empty());
}
