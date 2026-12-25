//! Syntax, diagnostics and model only; no database connection.
use l400_rpg_frontend::{
    Program,
    sql::{InstructionKind as I, Mode, SqlProgram, TransactionControl as T},
};
use std::collections::BTreeMap;
const DECL: &str = "**free\ndcl-s N int(5);\ndcl-s Text char(8);\ndcl-s Flag int(5);\n";
fn parse(body: &str) -> SqlProgram {
    SqlProgram::precompile(&format!("{DECL}{body}")).unwrap()
}
#[test]
fn explicit_resource_syntax_and_model_preserve_lexical_order() {
    let p = SqlProgram::precompile(include_str!("../examples/sql_cursor.rpgle")).unwrap();
    let steps = p.instructions();
    assert_eq!(steps.len(), 8);
    assert!(p.statements().is_empty());
    let I::DeclareCursor { name, query } = steps[0].kind() else {
        panic!()
    };
    assert_eq!(name, "ORDERS");
    assert_eq!(query.mode(), Mode::CursorSelect);
    assert!(query.targets().is_empty());
    assert_eq!(query.parameters()[0].name, "FILTER");
    assert!(matches!(steps[1].kind(), I::Transaction(T::Begin)));
    let I::FetchCursor { name, output } = steps[3].kind() else {
        panic!()
    };
    assert_eq!(name, "ORDERS");
    assert_eq!(output.targets().len(), 2);
    assert_eq!(output.targets()[1].indicator.as_deref(), Some("NULLFLAG"));
    assert!(matches!(steps[5].kind(), I::Transaction(T::Commit)));
    assert!(matches!(steps[6].kind(), I::Transaction(T::Begin)));
    assert!(matches!(steps[7].kind(), I::Transaction(T::Rollback)));
}
#[test]
fn supported_control_aliases_and_fetch_spellings_are_explicit() {
    for control in [
        "begin",
        "begin work",
        "begin transaction",
        "start transaction",
        "commit",
        "commit work",
        "commit transaction",
        "rollback",
        "rollback work",
        "rollback transaction",
    ] {
        assert!(matches!(
            parse(&format!("exec sql {control};")).instructions()[0].kind(),
            I::Transaction(_)
        ));
    }
    for fetch in [
        "fetch c",
        "fetch next c",
        "fetch from c",
        "fetch next from c",
    ] {
        parse(&format!(
            "exec sql declare c cursor for select 1;exec sql {fetch} into :N;"
        ));
    }
}
#[test]
fn duplicate_unknown_and_forward_cursor_references_have_diagnostics() {
    for body in [
        "exec sql open missing;",
        "exec sql close missing;",
        "exec sql fetch missing into :N;",
        "exec sql open c;exec sql declare c cursor for select 1;",
        "exec sql declare c cursor for select 1;exec sql declare C cursor for select 2;",
    ] {
        let e = SqlProgram::precompile(&format!("{DECL}{body}")).unwrap_err();
        assert!(e.message.contains("cursor") || e.message.contains("Cursor"));
        assert_eq!(e.line, 5);
    }
}
#[test]
fn unsupported_resource_options_are_rejected_without_silent_downgrade() {
    for body in [
        "declare c scroll cursor for select 1",
        "declare c cursor with hold for select 1",
        "declare c cursor for update t set x=1",
        "declare c cursor for select",
        "declare c cursor for select 1 into :N",
        "declare \"c\" cursor for select 1",
        "begin atomic",
        "begin isolation level serializable",
        "commit and chain",
        "rollback to savepoint s",
        "savepoint s",
        "start",
        "open c using :N",
        "close c extra",
        "fetch prior from c into :N",
        "fetch 2 from c into :N",
        "fetch c into :N for 2 rows",
    ] {
        let source = format!("{DECL}exec sql declare known cursor for select 1;exec sql {body};");
        let e = SqlProgram::precompile(&source).unwrap_err();
        assert!(e.line >= 5, "{body}");
    }
}
#[test]
fn fetch_targets_require_known_types_unique_roles_and_null_indicators() {
    for list in [
        "",
        "N",
        ":Missing",
        ":N :Text",
        ":N :N",
        ":N,:N",
        ":N:Flag,:Text:Flag",
        ":N,",
    ] {
        assert!(
            SqlProgram::precompile(&format!(
                "{DECL}exec sql declare c cursor for select 1;exec sql fetch c into {list};"
            ))
            .is_err(),
            "{list}"
        );
    }
    let e=SqlProgram::precompile("**free\ndcl-s N int(5);\nexec sql declare c cursor for select 1;\nexec sql fetch c into :Missing;").unwrap_err();
    assert_eq!((e.line, e.column), (4, 23));
}
#[test]
fn cursor_names_and_declaration_counts_are_bounded() {
    let valid = "C".repeat(63);
    parse(&format!(
        "exec sql declare {valid} cursor for select 1;exec sql open {valid};"
    ));
    for name in ["C".repeat(64), "_BAD".into(), "c.bad".into()] {
        assert!(
            SqlProgram::precompile(&format!(
                "{DECL}exec sql declare {name} cursor for select 1;"
            ))
            .is_err()
        );
    }
    let source = (0..65)
        .map(|i| format!("exec sql declare C{i} cursor for select 1;"))
        .collect::<String>();
    assert!(
        SqlProgram::precompile(&format!("{DECL}{source}"))
            .unwrap_err()
            .message
            .contains("64")
    );
}
#[test]
fn declare_select_keeps_literals_comments_and_neutral_parameter_slots() {
    let p = parse(
        "exec sql declare c /* ; */ cursor for select ':N; COMMIT',:N from t where note=$$FETCH ;$$;exec sql fetch c into :Text,:N;",
    );
    let steps = p.instructions();
    let I::DeclareCursor { query, .. } = steps[0].kind() else {
        panic!()
    };
    assert_eq!(query.parameters().len(), 1);
    assert!(query.query().contains("':N; COMMIT'"));
    assert!(query.query().contains("$$FETCH ;$$"));
    let I::FetchCursor { output, .. } = steps[1].kind() else {
        panic!()
    };
    let plan = query.for_fetch(output).unwrap();
    assert_eq!(plan.mode(), Mode::SelectInto);
    assert_eq!(plan.targets().len(), 2);
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    plan.apply_row(&mut f, &[Some("ok".into()), Some("3".into())])
        .unwrap();
    assert_eq!(f.text("N").unwrap(), "3");
}
#[test]
fn direct_statement_api_keeps_data_sql_separate_from_compile_time_declarations() {
    let p =
        parse("exec sql declare c cursor for select :N;exec sql commit;exec sql select 1 into :N;");
    assert_eq!(p.instructions().len(), 3);
    assert_eq!(p.statements().len(), 1);
    assert_eq!(p.statements()[0].mode(), Mode::SelectInto);
    assert!(Program::compile(&format!("{DECL}exec sql commit;")).is_err());
}
#[test]
fn cli_previews_resource_instructions_without_executing_sql() {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let mut child = Command::new(env!("CARGO_BIN_EXE_rpg-sql-plan"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(include_bytes!("../examples/sql_cursor.rpgle"))
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let out = String::from_utf8(output.stdout).unwrap();
    for text in [
        "PRECOMPILE ONLY",
        "DeclareCursor",
        "OpenCursor",
        "FetchCursor",
        "CloseCursor",
        "Transaction(Commit)",
    ] {
        assert!(out.contains(text), "{text}");
    }
}
