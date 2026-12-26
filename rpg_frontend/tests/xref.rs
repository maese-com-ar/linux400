use l400_rpg_frontend::{
    Program,
    xref::{Declaration, ParameterMode, SymbolId, Usage},
};
use std::process::Command;
const SOURCE: &str = include_str!("../examples/debug_values.rpgle");
fn id(scope: Option<&str>, name: &str) -> SymbolId {
    SymbolId {
        procedure: scope.map(str::to_string),
        name: name.into(),
    }
}
#[test]
fn exact_definitions_positions_reads_writes_calls_and_reference_arguments() {
    let p = Program::compile(SOURCE).unwrap();
    let x = p.cross_reference().unwrap();
    assert_eq!(x.definitions.len(), 5);
    assert_eq!(x.references.len(), 6);
    let n = &x.definitions[&id(None, "N")];
    assert_eq!(n.position.line, 3);
    assert_eq!(n.position.column, 7);
    assert_eq!(n.declaration, Declaration::Global);
    assert_eq!(n.data_type.as_deref(), Some("INT(5)"));
    let arg = &x.definitions[&id(Some("COMPUTE"), "ARG")];
    assert_eq!(arg.declaration, Declaration::Parameter);
    assert_eq!(arg.parameter_mode, Some(ParameterMode::Reference));
    let refs = x.references_to(&id(None, "N")).cloned().collect::<Vec<_>>();
    assert_eq!(refs.len(), 2);
    assert_eq!(refs[0].usage, Usage::ReferenceArgument);
    assert_eq!((refs[0].position.line, refs[0].position.column), (5, 15));
    assert_eq!(refs[0].parameter, Some(id(Some("COMPUTE"), "ARG")));
    assert_eq!(refs[1].usage, Usage::ReadWrite);
    let call = x
        .references
        .iter()
        .find(|r| r.usage == Usage::Call)
        .unwrap();
    assert_eq!((call.position.line, call.position.column), (5, 7));
    assert_eq!(call.symbol, id(None, "COMPUTE"));
    assert!(
        !x.references
            .iter()
            .any(|r| r.caller.is_some() && r.symbol == id(None, "N"))
    );
}
#[test]
fn lexical_shadowing_preserves_global_local_and_cross_procedure_targets() {
    let p = Program::compile(include_str!("../examples/typed_procedures.rpgle")).unwrap();
    let x = p.cross_reference().unwrap();
    assert!(x.definitions.contains_key(&id(None, "N")));
    assert!(x.definitions.contains_key(&id(Some("OUTER"), "N")));
    assert!(x.definitions.contains_key(&id(Some("TRIANGULAR"), "N")));
    assert!(
        x.references
            .iter()
            .any(|r| r.caller.as_deref() == Some("READGLOBAL") && r.symbol == id(None, "N"))
    );
    assert!(
        x.references
            .iter()
            .any(|r| r.caller.as_deref() == Some("OUTER") && r.symbol == id(Some("OUTER"), "N"))
    );
    assert!(
        !x.references
            .iter()
            .any(|r| r.caller.as_deref() == Some("OUTER") && r.symbol == id(None, "N"))
    );
}
#[test]
fn value_const_reference_and_converted_const_arguments_are_distinct() {
    let s = "**free\ndcl-s N int(5);\ndcl-s P packed(5:0);\nTake(N:N:N);\nTake(N:P:N+1);\ndcl-proc Take;dcl-pi *n;A int(5);B int(5) const;C int(5) value;end-pi;A+=B+C;end-proc;";
    let x = Program::compile(s).unwrap().cross_reference().unwrap();
    let actual = x
        .references
        .iter()
        .filter(|r| r.caller.is_none() && r.usage != Usage::Call)
        .map(|r| r.usage)
        .collect::<Vec<_>>();
    assert_eq!(
        actual,
        [
            Usage::ReferenceArgument,
            Usage::ConstArgument,
            Usage::Read,
            Usage::ReferenceArgument,
            Usage::Read,
            Usage::Read
        ]
    );
    assert_eq!(
        x.definitions[&id(Some("TAKE"), "B")].parameter_mode,
        Some(ParameterMode::Const)
    );
    assert_eq!(
        x.definitions[&id(Some("TAKE"), "C")].parameter_mode,
        Some(ParameterMode::Value)
    );
}
#[test]
fn field_definitions_and_qualified_occurrences_are_resolved_without_text_search() {
    let p = Program::compile(include_str!("../examples/line_amount.rpgle")).unwrap();
    let x = p.cross_reference().unwrap();
    assert_eq!(
        x.definitions[&id(None, "ITEM")].declaration,
        Declaration::Structure
    );
    assert_eq!(
        x.definitions[&id(None, "ITEM.PRICE")].declaration,
        Declaration::Field
    );
    assert!(
        x.references
            .iter()
            .any(|r| r.symbol == id(None, "ITEM.QTY") && r.usage == Usage::ReadWrite)
    );
    assert!(
        x.references
            .iter()
            .any(|r| r.symbol == id(None, "DETAIL.AMOUNT") && r.usage == Usage::Write)
    );
    assert_eq!(x.references_to(&id(None, "ITEM")).count(), 0);
}
#[test]
fn unreachable_branches_short_circuits_and_uninvoked_procedures_are_static_references() {
    let s = "**free\ndcl-s Flag ind;\ndcl-s N int(5);\nif *off;N=1;else;N=2;endif;\nFlag=*off and Test();\ndcl-proc Test;dcl-pi *n ind;end-pi;N+=1;return *on;end-proc;\ndcl-proc Never;N=4;end-proc;";
    let p = Program::compile(s).unwrap();
    let x = p.cross_reference().unwrap();
    assert!(
        x.references
            .iter()
            .any(|r| r.usage == Usage::Call && r.symbol.name == "TEST")
    );
    assert!(
        x.references
            .iter()
            .any(|r| r.caller.as_deref() == Some("NEVER") && r.symbol.name == "N")
    );
    assert_eq!(
        x.references
            .iter()
            .filter(|r| r.position.line == 4 && r.usage == Usage::Write)
            .count(),
        2
    );
    assert_eq!(
        p.execute(&Default::default()).unwrap().text("N").unwrap(),
        "2"
    );
}
#[test]
fn recursive_and_forward_calls_do_not_expand_callee_bodies() {
    let s = "**free\ndcl-s N int(5);\nAgain();\ndcl-proc Again;Again();end-proc;";
    let x = Program::compile(s).unwrap().cross_reference().unwrap();
    assert_eq!(x.references.len(), 2);
    assert!(
        x.references
            .iter()
            .all(|r| r.usage == Usage::Call && r.symbol.name == "AGAIN")
    );
}
#[test]
fn loop_condition_return_and_nested_expression_arguments_keep_occurrences() {
    let s = "**free\ndcl-s N int(5);\ndcl-s R int(5);\ndow N<2;N+=1;enddo;\nR=Outer(Inner(N)+N);\ndcl-proc Inner;dcl-pi *n int(5);X int(5) value;end-pi;return X;end-proc;\ndcl-proc Outer;dcl-pi *n int(5);X int(5) value;end-pi;return X;end-proc;";
    let x = Program::compile(s).unwrap().cross_reference().unwrap();
    assert_eq!(
        x.references
            .iter()
            .filter(|r| r.position.line == 5 && r.usage == Usage::Call)
            .count(),
        2
    );
    let reads = x
        .references
        .iter()
        .filter(|r| r.position.line == 5 && r.symbol.name == "N")
        .collect::<Vec<_>>();
    assert_eq!(reads.len(), 2);
    assert_eq!(reads[0].parameter, Some(id(Some("INNER"), "X")));
    assert_eq!(reads[1].parameter, Some(id(Some("OUTER"), "X")));
    assert!(
        x.references
            .iter()
            .any(|r| r.symbol.name == "N" && r.position.line == 4 && r.usage == Usage::Read)
    );
}
#[test]
fn comments_literals_and_initializers_are_not_symbol_occurrences() {
    let s = "**free\n// N and Ghost() are comments\ndcl-s N char(30) inz('Ghost N');\ndcl-s R char(30);\nR='N Ghost()';";
    let x = Program::compile(s).unwrap().cross_reference().unwrap();
    assert_eq!(x.references.len(), 1);
    assert_eq!(x.references[0].symbol.name, "R");
    assert!(!x.listing(None).unwrap().contains("Ghost"));
}
#[test]
fn analysis_is_deterministic_and_does_not_change_compilation_or_execution() {
    let p = Program::compile(SOURCE).unwrap();
    let emitted = p.emit_rust_module().unwrap();
    let before = p.execute(&Default::default()).unwrap();
    let a = p.cross_reference().unwrap();
    let b = p.cross_reference().unwrap();
    assert_eq!(a, b);
    assert_eq!(a.listing(None).unwrap(), b.listing(None).unwrap());
    assert_eq!(p.emit_rust_module().unwrap(), emitted);
    let after = p.execute(&Default::default()).unwrap();
    for n in p.variables() {
        assert_eq!(before.text(&n).unwrap(), after.text(&n).unwrap());
    }
}
#[test]
fn explicit_fixed_frontend_retains_physical_source_positions() {
    let p = Program::compile_fixed(include_str!("../examples/column_records.rpgle")).unwrap();
    let x = p.cross_reference().unwrap();
    assert!(!x.references.is_empty());
    assert!(x.references.iter().all(|r| r.position.column >= 8));
    assert!(x.definitions.values().all(|d| d.position.column >= 8));
}
#[test]
fn exact_symbol_filter_separates_scopes_and_unknown_symbols_fail() {
    let p = Program::compile(include_str!("../examples/typed_procedures.rpgle")).unwrap();
    let x = p.cross_reference().unwrap();
    let list = x.listing(Some(&id(Some("OUTER"), "N"))).unwrap();
    assert!(list.contains("DEF\tOUTER\tN"));
    assert!(!list.contains("DEF\t*GLOBAL\tN"));
    assert!(!list.contains("\t*GLOBAL/N\t"));
    assert!(x.listing(Some(&id(Some("MISSING"), "N"))).is_err());
}
fn cli(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_rpg-xref"))
        .args(args)
        .output()
        .unwrap()
}
#[test]
fn cli_outputs_stable_tsv_and_exact_lexical_symbol_filter() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/debug_values.rpgle");
    let full = cli(&["--source", path]);
    assert!(full.status.success());
    let text = String::from_utf8(full.stdout).unwrap();
    assert!(text.starts_with("RPG-XREF1 STATIC_DIRECT_NOT_RUNTIME_EFFECTS\n"));
    assert!(text.contains("ReferenceArgument\t*GLOBAL/N\tCOMPUTE/ARG"));
    let filtered = cli(&["--source", path, "--symbol", "compute/arg"]);
    assert!(filtered.status.success());
    assert!(String::from_utf8_lossy(&filtered.stdout).contains("DEF\tCOMPUTE\tARG"));
}
#[test]
fn cli_rejects_unknown_options_and_symbols_without_partial_stdout() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/debug_values.rpgle");
    for args in [
        vec!["--source", path, "--symbol", "*GLOBAL/MISSING"],
        vec!["--source", path, "--source", path],
        vec!["--source", path, "--sql"],
        vec!["--source", path, "--symbol", "invalid"],
        vec!["--source", path, "--fixed"],
    ] {
        let r = cli(&args);
        assert_eq!(r.status.code(), Some(2));
        assert!(r.stdout.is_empty());
    }
}
