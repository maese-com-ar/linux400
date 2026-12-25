use l400_rpg_frontend::{
    io::IoProgram,
    sql::SqlProgram,
    xref::{Index, ResourceId, ResourceKind as K, ResourceUsage as R, SymbolId, Usage as U},
};
use std::process::Command;
fn id(scope: Option<&str>, name: &str) -> SymbolId {
    SymbolId {
        procedure: scope.map(str::to_string),
        name: name.into(),
    }
}
fn resource(kind: K, name: &str) -> ResourceId {
    ResourceId {
        kind,
        name: name.into(),
    }
}
fn uses(x: &Index, scope: Option<&str>, name: &str) -> Vec<(usize, usize, U)> {
    x.references_to(&id(scope, name))
        .map(|r| (r.position.line, r.position.column, r.usage))
        .collect()
}
const SQL: &str = "**free\ndcl-s Wanted int(5);\ndcl-s Value packed(8:2);\ndcl-s NullIn int(5);\ndcl-s NullOut int(5);\nexec sql select amount into :Value indicator :NullOut\n  from synthetic where id=:Wanted :NullIn and n=:Wanted;\n";
#[test]
fn sql_hosts_and_null_indicators_have_exact_positions_and_roles() {
    let x = SqlProgram::precompile(SQL)
        .unwrap()
        .cross_reference()
        .unwrap();
    assert_eq!(uses(&x, None, "VALUE"), [(6, 30, U::SqlOutput)]);
    assert_eq!(uses(&x, None, "NULLOUT"), [(6, 47, U::SqlNullOutput)]);
    assert_eq!(
        uses(&x, None, "WANTED"),
        [(7, 28, U::SqlInput), (7, 50, U::SqlInput)]
    );
    assert_eq!(uses(&x, None, "NULLIN"), [(7, 36, U::SqlNullInput)]);
    assert!(x.resources.is_empty());
    assert_eq!(x.references.len(), 5);
}
#[test]
fn local_hosts_and_global_null_indicators_resolve_independently() {
    let s = "**free\ndcl-s N int(5);\ndcl-s Flag int(5);\nWork();\ndcl-proc Work;\n dcl-s N int(5);\n exec sql select n into :N :Flag from synthetic where n=:N;\nend-proc;\n";
    let x = SqlProgram::precompile(s)
        .unwrap()
        .cross_reference()
        .unwrap();
    assert!(uses(&x, None, "N").is_empty());
    assert_eq!(
        uses(&x, Some("WORK"), "N"),
        [(7, 26, U::SqlOutput), (7, 58, U::SqlInput)]
    );
    assert_eq!(uses(&x, None, "FLAG"), [(7, 29, U::SqlNullOutput)]);
    assert!(
        x.references
            .iter()
            .filter(|r| r.usage != U::Call)
            .all(|r| r.caller.as_deref() == Some("WORK"))
    );
}
#[test]
fn global_host_and_local_null_indicator_are_not_conflated() {
    let s = "**free\ndcl-s N int(5);\ndcl-s Flag int(5);\ndcl-proc Work;\ndcl-s Flag int(5);\nexec sql insert into synthetic values(:N :Flag);\nend-proc;\n";
    let x = SqlProgram::precompile(s)
        .unwrap()
        .cross_reference()
        .unwrap();
    assert_eq!(uses(&x, None, "N"), [(6, 40, U::SqlInput)]);
    assert_eq!(uses(&x, Some("WORK"), "FLAG"), [(6, 43, U::SqlNullInput)]);
    assert!(uses(&x, None, "FLAG").is_empty());
}
#[test]
fn cursor_parameters_are_deferred_binding_sites_not_reads_at_open() {
    let s = "**free\ndcl-s N int(5);\ndcl-s Flag int(5);\nexec sql declare C cursor for select n from synthetic where n>:N :Flag;\nexec sql open C;\nexec sql fetch next from C into :N :Flag;\nexec sql close C;\n";
    let x = SqlProgram::precompile(s)
        .unwrap()
        .cross_reference()
        .unwrap();
    assert_eq!(
        uses(&x, None, "N"),
        [(4, 64, U::CursorInput), (6, 34, U::SqlOutput)]
    );
    assert_eq!(
        uses(&x, None, "FLAG"),
        [(4, 67, U::CursorNullInput), (6, 37, U::SqlNullOutput)]
    );
    let c = resource(K::Cursor, "C");
    let d = &x.resources[&c];
    assert_eq!((d.position.line, d.position.column), (4, 18));
    assert_eq!(
        x.references_to_resource(&c)
            .map(|r| (r.position.line, r.position.column, r.usage))
            .collect::<Vec<_>>(),
        [(5, 15, R::Open), (6, 26, R::Fetch), (7, 16, R::Close)]
    );
    assert!(!x.references.iter().any(|r| r.position.line == 5));
}
#[test]
fn file_and_cursor_with_the_same_name_remain_distinct() {
    let s = "**free\ndcl-f C keyed usage(*input);\ndcl-s Wanted int(5);\ndcl-ds Row qualified;N int(5);end-ds;\nchain Wanted C Row;\nexec sql declare C cursor for select n from synthetic;\nexec sql open C;exec sql fetch C into :Wanted;exec sql close C;\n";
    let x = SqlProgram::precompile_with_records(s)
        .unwrap()
        .cross_reference()
        .unwrap();
    assert!(x.definitions.contains_key(&id(None, "WANTED")));
    assert_eq!(x.resources.len(), 2);
    assert_eq!(x.references_to_resource(&resource(K::File, "C")).count(), 1);
    assert_eq!(
        x.references_to_resource(&resource(K::Cursor, "C")).count(),
        3
    );
    assert_eq!(
        uses(&x, None, "WANTED"),
        [(5, 7, U::Read), (7, 40, U::SqlOutput)]
    );
}
#[test]
fn record_operations_and_status_references_point_to_the_file_operand() {
    let source = include_str!("../examples/record_input.rpgle");
    let x = IoProgram::compile(source)
        .unwrap()
        .cross_reference()
        .unwrap();
    let file = resource(K::File, "ORDERS");
    let d = &x.resources[&file];
    assert_eq!((d.position.line, d.position.column), (3, 7));
    let refs = x.references_to_resource(&file).collect::<Vec<_>>();
    for expected in [
        R::Chain,
        R::Setll,
        R::Read,
        R::Reade,
        R::FoundStatus,
        R::EqualStatus,
        R::EofStatus,
    ] {
        assert!(refs.iter().any(|r| r.usage == expected), "{expected:?}");
    }
    for r in refs {
        assert_eq!(
            &source.lines().nth(r.position.line - 1).unwrap()[r.position.column - 1..][..6]
                .to_ascii_uppercase(),
            "ORDERS"
        );
    }
    assert!(
        x.resource_references
            .iter()
            .any(|r| r.caller.as_deref() == Some("READSAME") && r.usage == R::Reade)
    );
}
#[test]
fn record_sources_and_destinations_use_whole_ds_not_fake_field_sites() {
    let s = "**free\ndcl-f Orders keyed usage(*update:*output:*delete);\ndcl-ds Row qualified;N int(5);end-ds;\nchain 1 Orders Row;\nwrite Orders Row;\nupdate Orders Row;\ndelete Orders;\nsetll 1 Orders;\nread Orders Row;\nreade 1 Orders Row;\n";
    let x = IoProgram::compile(s).unwrap().cross_reference().unwrap();
    assert_eq!(
        uses(&x, None, "ROW"),
        [
            (4, 16, U::RecordOutput),
            (5, 14, U::RecordInput),
            (6, 15, U::RecordInput),
            (9, 13, U::RecordOutput),
            (10, 16, U::RecordOutput)
        ]
    );
    assert!(uses(&x, None, "ROW.N").is_empty());
    assert_eq!(
        x.resource_references
            .iter()
            .map(|r| r.usage)
            .collect::<Vec<_>>(),
        [
            R::Chain,
            R::Write,
            R::Update,
            R::Delete,
            R::Setll,
            R::Read,
            R::Reade
        ]
    );
}
#[test]
fn record_key_expressions_keep_calls_arguments_and_local_scope() {
    let s = "**free\ndcl-f Orders keyed usage(*input);\ndcl-ds Row qualified;N int(5);end-ds;\ndcl-s Key int(5);\nchain Twice(Key) Orders Row;\ndcl-proc Twice;dcl-pi *n int(5);A int(5) const;end-pi;return A*2;end-proc;\n";
    let x = IoProgram::compile(s).unwrap().cross_reference().unwrap();
    assert_eq!(uses(&x, None, "KEY"), [(5, 13, U::ConstArgument)]);
    assert_eq!(uses(&x, None, "TWICE"), [(5, 7, U::Call)]);
    assert_eq!(
        x.references_to(&id(None, "KEY")).next().unwrap().parameter,
        Some(id(Some("TWICE"), "A"))
    );
}
#[test]
fn dead_branches_and_uninvoked_procedures_are_indexed_without_execution() {
    let s = "**free\ndcl-f Orders keyed usage(*output);\ndcl-ds Row qualified;N int(5);end-ds;\nif *off;write Orders Row;exec sql insert into synthetic values(:Row.N);endif;\nreturn;\ndcl-proc Never;exec sql select n into :Row.N from synthetic;end-proc;\n";
    let p = SqlProgram::precompile_with_records(s).unwrap();
    let before = p.native_contract();
    let emitted = p.emit_rust_module().unwrap();
    let a = p.cross_reference().unwrap();
    let b = p.cross_reference().unwrap();
    assert_eq!(a, b);
    assert_eq!(p.native_contract(), before);
    assert_eq!(p.emit_rust_module().unwrap(), emitted);
    assert_eq!(a.references_to(&id(None, "ROW.N")).count(), 2);
    assert_eq!(
        a.references_to_resource(&resource(K::File, "ORDERS"))
            .count(),
        1
    );
    assert!(
        a.references
            .iter()
            .any(|r| r.caller.as_deref() == Some("NEVER") && r.usage == U::SqlOutput)
    );
}
#[test]
fn sql_quotes_comments_and_casts_do_not_manufacture_host_references() {
    let s = "**free\ndcl-s N int(5);\n// :Missing and DCL-F Fake are comments\nexec sql select ':Missing', \"colon:Name\", $$:Missing$$, E':Missing' into :N\n from synthetic /* :Missing /* :Other */ */ where n=:N::integer -- :Missing\n;\n";
    let x = SqlProgram::precompile(s)
        .unwrap()
        .cross_reference()
        .unwrap();
    assert_eq!(x.references.len(), 2);
    assert!(x.resources.is_empty());
    assert!(x.references.iter().all(|r| r.symbol.name == "N"));
}
#[test]
fn transactions_do_not_fabricate_sqlstate_or_resource_occurrences() {
    let s = "**free\ndcl-s State char(5);\nexec sql begin;exec sql commit;exec sql rollback;\n";
    let x = SqlProgram::precompile(s)
        .unwrap()
        .cross_reference()
        .unwrap();
    assert!(x.references.is_empty());
    assert!(x.resources.is_empty());
    assert!(x.resource_references.is_empty());
}
#[test]
fn exact_symbol_filter_excludes_resource_rows_and_other_scope() {
    let p =
        SqlProgram::precompile_with_records(include_str!("../examples/sql_records.rpgle")).unwrap();
    let x = p.cross_reference().unwrap();
    let rows = x.listing(Some(&id(None, "ROW"))).unwrap();
    assert!(rows.contains("RecordInput"));
    assert!(rows.contains("RecordOutput"));
    assert!(!rows.contains("RESDEF"));
    assert!(!rows.contains("RESREF"));
    assert!(!rows.contains("ROW.AMOUNT"));
    assert!(x.listing(Some(&id(Some("ADJUST"), "MISSING"))).is_err());
}
fn cli(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_rpg-xref"))
        .args(args)
        .output()
        .unwrap()
}
#[test]
fn cli_explicit_profiles_match_api_complete_listing() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    for (profile, file) in [
        ("sql", "sql_local_hosts.rpgle"),
        ("io", "record_mutations.rpgle"),
        ("sql-io", "sql_records.rpgle"),
    ] {
        let source = std::fs::read_to_string(root.join("examples").join(file)).unwrap();
        let index = match profile {
            "sql" => SqlProgram::precompile(&source)
                .unwrap()
                .cross_reference()
                .unwrap(),
            "io" => IoProgram::compile(&source)
                .unwrap()
                .cross_reference()
                .unwrap(),
            _ => SqlProgram::precompile_with_records(&source)
                .unwrap()
                .cross_reference()
                .unwrap(),
        };
        let path = root.join("examples").join(file);
        let result = cli(&["--source", path.to_str().unwrap(), "--profile", profile]);
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert_eq!(
            String::from_utf8(result.stdout).unwrap(),
            index.listing(None).unwrap()
        );
        assert!(result.stderr.is_empty());
    }
}
#[test]
fn cli_rejects_wrong_or_duplicate_profiles_and_never_outputs_partial_listing() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/sql_records.rpgle");
    let file = path.to_str().unwrap();
    for args in [
        vec!["--source", file],
        vec!["--source", file, "--profile", "sql"],
        vec!["--source", file, "--profile", "io"],
        vec!["--source", file, "--profile", "bogus"],
        vec![
            "--source",
            file,
            "--profile",
            "sql-io",
            "--profile",
            "sql-io",
        ],
        vec!["--source", file, "--fixed", "--profile", "sql-io"],
        vec![
            "--source",
            file,
            "--profile",
            "sql-io",
            "--symbol",
            "*GLOBAL/MISSING",
        ],
    ] {
        let r = cli(&args);
        assert!(!r.status.success());
        assert!(r.stdout.is_empty());
        assert!(!r.stderr.is_empty());
    }
}

#[test]
fn cursor_and_variable_namespace_does_not_erase_either_definition() {
    let s = "**free\ndcl-s C int(5);\nexec sql declare C cursor for select n from synthetic;\nexec sql open C;exec sql fetch C into :C;exec sql close C;\n";
    let x = SqlProgram::precompile(s)
        .unwrap()
        .cross_reference()
        .unwrap();
    assert_eq!(
        x.references_to_resource(&resource(K::Cursor, "C")).count(),
        3
    );
    assert_eq!(uses(&x, None, "C"), [(4, 40, U::SqlOutput)]);
    assert!(x.definitions.contains_key(&id(None, "C")));
    assert!(x.resources.contains_key(&resource(K::Cursor, "C")));
}
