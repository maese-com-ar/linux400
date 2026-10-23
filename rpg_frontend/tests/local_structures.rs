use l400_rpg_frontend::{
    Program,
    debug::{Command, Options, Status},
    io::IoProgram,
    sql::SqlProgram,
    xref::{Declaration, SymbolId},
};
use std::collections::BTreeMap;

const SOURCE: &str = include_str!("../examples/local_structures.rpgle");

#[test]
fn local_qualified_structures_reinitialize_and_keep_recursive_activations_private() {
    let program = Program::compile(SOURCE).unwrap();
    let result = program.execute(&BTreeMap::new()).unwrap();
    for (name, expected) in [
        ("First", "37.50"),
        ("Second", "50.00"),
        ("Sum", "6"),
        ("Seen", "4"),
        ("Flag", "*ON"),
    ] {
        assert_eq!(result.text(name).unwrap(), expected, "{name}");
    }
    assert_eq!(program.variables().len(), 6);
    assert!(result.text("Detail.Qty").is_err());
    assert!(result.text("Detail").is_err());
}

#[test]
fn qualified_local_fields_have_scope_aware_declarations_and_references() {
    let index = Program::compile(SOURCE).unwrap().cross_reference().unwrap();
    for procedure in ["LINE", "TRIANGULAR", "CHECK"] {
        let id = SymbolId {
            procedure: Some(procedure.into()),
            name: "DETAIL".into(),
        };
        assert_eq!(index.definitions[&id].declaration, Declaration::Structure);
    }
    let field = SymbolId {
        procedure: Some("LINE".into()),
        name: "DETAIL.QTY".into(),
    };
    assert_eq!(index.definitions[&field].declaration, Declaration::Field);
    assert!(index.references.iter().any(|r| r.symbol == field));
    assert!(
        !index
            .definitions
            .keys()
            .any(|id| id.procedure.is_none() && id.name.starts_with("DETAIL"))
    );
}

#[test]
fn debugger_observes_local_fields_and_live_reference_aliases_without_global_leaks() {
    let program = Program::compile(SOURCE).unwrap();
    let mut saw_detail = false;
    let mut saw_alias = false;
    let report = program
        .debug(&BTreeMap::new(), &Options::default(), |stop| {
            if let Some(value) = stop.variables.get("DETAIL.PRICE") {
                assert!(value.local);
                assert_eq!(value.text, "12.50");
                saw_detail = true;
            }
            if stop
                .stack
                .last()
                .is_some_and(|s| s.procedure.as_deref() == Some("BUMP"))
            {
                assert_eq!(stop.variables["VALUE"].text, stop.variables["OBSERVE"].text);
                assert!(stop.variables["OBSERVE"].readonly);
                saw_alias = true;
            }
            assert!(!stop.globals.keys().any(|name| name.starts_with("DETAIL")));
            Command::StepInto
        })
        .unwrap();
    assert_eq!(report.status, Status::Completed);
    assert!(saw_detail && saw_alias);
}

#[test]
fn a_callee_and_main_cannot_read_another_procedures_local_structure() {
    for source in [
        "**free\ndcl-s R int(5);R=Detail.N;dcl-proc P;dcl-ds Detail qualified;N int(5);end-ds;end-proc;",
        "**free\ndcl-s R int(5);P();dcl-proc P;dcl-ds Detail qualified;N int(5);end-ds;Q();end-proc;dcl-proc Q;R=Detail.N;end-proc;",
    ] {
        assert!(Program::compile(source).is_err());
    }
}

#[test]
fn local_structure_names_cannot_conflict_with_scalar_parameter_global_or_procedure() {
    for declarations in [
        "dcl-s Detail int(5);dcl-ds Detail qualified;N int(5);end-ds;",
        "dcl-ds Detail qualified;N int(5);end-ds;dcl-s Detail int(5);",
        "dcl-ds Detail qualified;N int(5);N int(5);end-ds;",
        "dcl-ds Detail qualified;N int(5);end-ds;dcl-ds Detail qualified;M int(5);end-ds;",
        "dcl-ds P qualified;N int(5);end-ds;",
    ] {
        assert!(
            Program::compile(&format!("**free\nP();dcl-proc P;{declarations}end-proc;")).is_err(),
            "{declarations}"
        );
    }
    for global in [
        "dcl-s Detail int(5);",
        "dcl-ds Detail qualified;G int(5);end-ds;",
    ] {
        assert!(
            Program::compile(&format!(
                "**free\n{global}P();dcl-proc P;dcl-ds Detail qualified;N int(5);end-ds;end-proc;"
            ))
            .is_err()
        );
    }
    assert!(Program::compile("**free\nP(1);dcl-proc P;dcl-pi *n;Detail int(5) value;end-pi;dcl-ds Detail qualified;N int(5);end-ds;end-proc;").is_err());
}

#[test]
fn local_structures_keep_existing_shape_type_initialization_and_resource_limits() {
    for declaration in [
        "dcl-ds Detail;N int(5);end-ds;",
        "dcl-ds Detail qualified;end-ds;",
        "dcl-ds Detail qualified;N int(5) inz(40000);end-ds;",
        "dcl-ds Detail qualified;N char(2) inz('long');end-ds;",
        "dcl-ds Detail qualified;N int(5) dim(2);end-ds;",
    ] {
        assert!(
            Program::compile(&format!("**free\nP();dcl-proc P;{declaration}end-proc;")).is_err()
        );
    }
    let fields = (0..129)
        .map(|n| format!("N{n} int(5);"))
        .collect::<String>();
    assert!(
        Program::compile(&format!(
            "**free\nP();dcl-proc P;dcl-ds Detail qualified;{fields}end-ds;end-proc;"
        ))
        .is_err()
    );
    let structures = (0..33)
        .map(|n| format!("dcl-ds D{n} qualified;N int(5);end-ds;"))
        .collect::<String>();
    assert!(Program::compile(&format!("**free\nP();dcl-proc P;{structures}end-proc;")).is_err());
}

#[test]
fn record_io_targets_still_require_global_structures_and_namespaces_cannot_collide() {
    let error = IoProgram::compile("**free\ndcl-f Orders usage(*input);P();dcl-proc P;dcl-ds Detail qualified;N int(5);end-ds;read Orders Detail;end-proc;").unwrap_err();
    assert!(error.message.contains("global QUALIFIED"), "{error}");
    assert!(IoProgram::compile("**free\ndcl-f Orders usage(*input);P();dcl-proc P;dcl-ds Orders qualified;N int(5);end-ds;end-proc;").is_err());
}

#[test]
fn local_qualified_sql_hosts_use_the_live_procedure_scope_and_do_not_escape() {
    let program = SqlProgram::precompile("**free\ndcl-s Result int(5);Result=P();dcl-proc P;dcl-pi *n int(5);end-pi;dcl-ds Detail qualified;N int(5) inz(7);end-ds;exec sql select 8 into :Detail.N;return Detail.N;end-proc;").unwrap();
    let mut frame = program.host_frame(&BTreeMap::new()).unwrap();
    let mut calls = 0;
    program
        .execute_with(&mut frame, |plan, active| {
            calls += 1;
            assert_eq!(active.text("Detail.N").unwrap(), "7");
            let l400_rpg_frontend::sql::InstructionKind::Statement(plan) = plan.kind() else {
                panic!("expected SELECT statement")
            };
            plan.apply_row(active, &[Some("8".into())]).unwrap();
            Ok::<_, ()>(())
        })
        .unwrap();
    assert_eq!(calls, 1);
    assert_eq!(frame.text("Result").unwrap(), "8");
    assert!(frame.text("Detail.N").is_err());
}
