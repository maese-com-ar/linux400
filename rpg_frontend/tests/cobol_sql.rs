use l400_rpg_frontend::{cobol_sql::CobolSqlProgram, sql::HostType};
use std::{
    collections::BTreeMap,
    io::Write,
    process::{Command, Stdio},
};
const SOURCE: &str = include_str!("../examples/sql_hosts.cob");
fn parse(s: &str) -> CobolSqlProgram {
    CobolSqlProgram::precompile(s, "CSQL").unwrap()
}
#[test]
fn real_source_preserves_cobol_flow_and_uses_shared_typed_plans() {
    let p = parse(SOURCE);
    assert_eq!(p.hosts().len(), 4);
    assert_eq!(p.sql_program().statements().len(), 2);
    assert_eq!(
        p.hosts()[1].kind,
        HostType::Decimal {
            precision: 18,
            scale: 2
        }
    );
    let generated = p.generated_source();
    assert!(generated.contains("add 0.02 to PRICE end-add"));
    assert!(!generated.contains("exec sql"));
    assert!(generated.contains("PERFORM CSQL-STMT-0"));
    assert!(generated.contains("PROCEDURE DIVISION USING CSQL-CONTEXT."));
    assert!(p.c_source().contains("memcmp(ctx->contract"));
}
#[test]
fn codec_roundtrip_retains_exact_decimal_char_and_signed_indicator() {
    let p = parse(SOURCE);
    let mut f = p.sql_program().host_frame(&BTreeMap::new()).unwrap();
    f.set("H0", "x';--").unwrap();
    f.set("H1", "9007199254740992.03").unwrap();
    f.set("H2", "-32768").unwrap();
    f.set("H3", "02000").unwrap();
    let b = p.encode_frame(&f).unwrap();
    let round = p.decode_frame(&b).unwrap();
    assert_eq!(round.text("H1").unwrap(), "9007199254740992.03");
    assert_eq!(round.text("H0").unwrap(), "x';--   ");
    assert_eq!(round.text("H2").unwrap(), "-32768");
    let bound = p.sql_program().statements()[1].bind(&round).unwrap();
    assert_eq!(bound.parameters[0].text, None);
    assert!(!bound.query.contains("x';--"));
    let mut bad = b;
    bad[0] ^= 1;
    assert!(p.decode_frame(&bad).is_err());
}
#[test]
fn hyphenated_hosts_and_literals_comments_casts_keep_raw_sql() {
    let s = SOURCE
        .replace(
            "select amount into",
            "select ':END-EXEC;No' || $q$END-EXEC :No;$q$ /* END-EXEC :No */ into",
        )
        .replace(
            "customer=:CUST-ID",
            "customer=:CUST-ID::text -- END-EXEC :No\n",
        );
    let p = parse(&s);
    let plan = p.sql_program().statements()[0];
    assert_eq!(plan.parameters().len(), 1);
    assert!(plan.query().contains("$q$END-EXEC :No;$q$"));
    assert!(plan.query().contains("::text -- END-EXEC :No"));
    assert!(plan.line() > 10);
}
#[test]
fn unresolved_resources_and_unsupported_sql_are_rejected_without_output() {
    for sql in [
        "open c",
        "fetch c into :PRICE",
        "close c",
        "include SQLCA",
        "whenever sqlerror continue",
    ] {
        let s=SOURCE.replacen("select amount into :PRICE :NULL-FLAG\n        from synthetic_orders where customer=:CUST-ID",sql,1);
        assert!(CobolSqlProgram::precompile(&s, "CSQL").is_err(), "{sql}");
    }
}
#[test]
fn unsupported_or_ambiguous_storage_and_declared_state_are_rejected() {
    for (from, to) in [
        ("01 PRICE", "05 PRICE"),
        ("comp-3.", "comp-3 value 1."),
        ("x(8)", "x(256)"),
        ("s9(16)v9(2)", "s9(31)v9(2)"),
        ("s9(4) comp-5", "s9(8) comp-5"),
        ("01 SQLSTATE pic x(5)", "01 SQLSTATE pic x(6)"),
        ("01 NULL-FLAG", "01 PRICE"),
        (
            "working-storage section.",
            "working-storage section.\ncopy 'no'.",
        ),
        ("procedure division.", "procedure division using arg."),
        (
            "program-id. COBSQLCASE.",
            "program-id. COBSQLCASE.\n01 CSQL-WIRE-RECORD pic x(1).",
        ),
    ] {
        assert!(
            CobolSqlProgram::precompile(&SOURCE.replacen(from, to, 1), "CSQL").is_err(),
            "{to}"
        );
    }
}
#[test]
fn malformed_hosts_sqlstate_targets_and_multiple_statements_are_rejected() {
    for (from, to) in [
        (":CUST-ID", ": MISSING"),
        (":CUST-ID", ":UNKNOWN"),
        (":CUST-ID", ":CUST-ID OF REC"),
        (":CUST-ID", ":CUST-ID(1)"),
        (":PRICE :NULL-FLAG", ":SQLSTATE"),
        ("end-exec\n    if CSQL", "; end-exec\n    if CSQL"),
        ("exec sql begin declare section end-exec.", ""),
        ("end program COBSQLCASE.", ""),
        (
            "exec sql\n        select",
            "exec sql\n        select /* unterminated",
        ),
    ] {
        assert!(
            CobolSqlProgram::precompile(&SOURCE.replacen(from, to, 1), "CSQL").is_err(),
            "{to}"
        );
    }
}
#[test]
fn prefix_and_source_limits_are_explicit() {
    for p in ["bad", "CSQL-TOO-LONG-PREFIX", "CSQL_", "0SQL"] {
        assert!(CobolSqlProgram::precompile(SOURCE, p).is_err(), "{p}");
    }
    assert!(
        CobolSqlProgram::precompile(&format!("{}{}", SOURCE, " ".repeat(65536)), "CSQL").is_err()
    );
    assert!(CobolSqlProgram::precompile(&SOURCE.replace("C001", "é001"), "CSQL").is_err());
}
#[test]
fn exact_source_and_prefix_form_bridge_contract() {
    let p = parse(SOURCE);
    let q = parse(&format!("{SOURCE}\n*> distinct source\n"));
    assert_ne!(p.contract(), q.contract());
    let q = CobolSqlProgram::precompile(&SOURCE.replace("CSQL-STATUS", "OTHER-STATUS"), "OTHER")
        .unwrap();
    assert_ne!(p.contract(), q.contract());
}
#[test]
fn cli_generates_complete_source_and_rejects_before_writing() {
    let run = |input: &str, args: &[&str]| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_cobol-sql"))
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let write_result = c.stdin.take().unwrap().write_all(input.as_bytes());
        let output = c.wait_with_output().unwrap();
        if let Err(error) = write_result {
            assert_eq!(error.kind(), std::io::ErrorKind::BrokenPipe);
            assert!(
                !output.status.success(),
                "successful CLI must consume its input"
            );
        }
        output
    };
    let good = run(SOURCE, &["--prefix", "CSQL", "--part", "cobol"]);
    assert!(good.status.success());
    assert_eq!(
        String::from_utf8(good.stdout).unwrap(),
        parse(SOURCE).generated_source()
    );
    for (input, args) in [
        (SOURCE, vec!["--prefix", "CSQL", "--part", "other"]),
        ("not a program", vec!["--prefix", "CSQL", "--part", "c"]),
    ] {
        let out = run(input, &args);
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
    }
}

const CURSOR: &str = include_str!("../examples/sql_cursor.cob");
#[test]
fn cursor_model_uses_shared_resources_and_declaration_has_no_runtime_call() {
    use l400_rpg_frontend::sql::{InstructionKind as I, TransactionControl as T};
    let p = CobolSqlProgram::precompile(CURSOR, "CCUR").unwrap();
    let instructions = p.sql_program().instructions();
    assert_eq!(instructions.len(), 6);
    assert!(matches!(instructions[0].kind(),I::DeclareCursor{name,..} if name=="ORDERS"));
    assert!(matches!(instructions[1].kind(), I::Transaction(T::Begin)));
    assert!(matches!(instructions[2].kind(), I::OpenCursor { .. }));
    let I::FetchCursor { output, .. } = instructions[3].kind() else {
        panic!("fetch expected")
    };
    assert_eq!(output.targets().len(), 2);
    assert!(matches!(instructions[4].kind(), I::CloseCursor { .. }));
    assert!(matches!(instructions[5].kind(), I::Transaction(T::Commit)));
    assert!(p.generated_source().contains("CONTINUE"));
    assert!(!p.generated_source().contains("CCUR-STMT-0"));
    assert!(p.generated_source().contains("CCUR-STMT-3"));
    assert!(p.contract().starts_with("L400COBSQL2|"));
}
#[test]
fn cobol_resource_names_must_be_unique_declared_before_use_and_bounded() {
    for s in [CURSOR.replace("open ORDERS","open MISSING"),CURSOR.replace("exec sql begin work", "exec sql declare ORDERS cursor for select amount from t end-exec\n    exec sql begin work"),CURSOR.replace("    exec sql declare ORDERS", "    exec sql open ORDERS end-exec\n    exec sql declare ORDERS"),CURSOR.replace("ORDERS","BAD-NAME")] {
        assert!(CobolSqlProgram::precompile(&s,"CCUR").is_err());
    }
    let declarations = (0..65)
        .map(|i| format!("exec sql declare C{i} cursor for select amount from t end-exec\n"))
        .collect::<String>();
    let s = SOURCE.replace(
        "procedure division.",
        &format!("procedure division.\n{declarations}"),
    );
    assert!(
        CobolSqlProgram::precompile(&s, "CSQL")
            .unwrap_err()
            .message
            .contains("64 cursor")
    );
}
#[test]
fn unsupported_cursor_transaction_variants_do_not_silently_degrade() {
    for (from, to) in [
        ("no scroll", "scroll"),
        ("without hold", "with hold"),
        ("fetch next from", "fetch prior from"),
        ("into :PRICE :NULL-FLAG, :LABEL-TEXT", "into :PRICE, :PRICE"),
        (
            "into :PRICE :NULL-FLAG, :LABEL-TEXT",
            "into :PRICE :NULL-FLAG, :SQLSTATE",
        ),
        ("begin work", "begin isolation level serializable"),
        ("commit work", "commit and chain"),
        ("close ORDERS", "close ORDERS release"),
    ] {
        assert!(
            CobolSqlProgram::precompile(&CURSOR.replace(from, to), "CCUR").is_err(),
            "{to}"
        );
    }
}
#[test]
fn declared_query_hosts_and_fetch_outputs_keep_original_cobol_slots() {
    use l400_rpg_frontend::sql::InstructionKind as I;
    let p = CobolSqlProgram::precompile(CURSOR, "CCUR").unwrap();
    let mut f = p.sql_program().host_frame(&BTreeMap::new()).unwrap();
    f.set("H0", "C001").unwrap();
    let instructions = p.sql_program().instructions();
    let I::DeclareCursor { query, .. } = instructions[0].kind() else {
        panic!("declare expected")
    };
    let bound = query.bind(&f).unwrap();
    assert_eq!(bound.parameters[0].text.as_deref(), Some("C001    "));
    assert!(
        bound
            .parts()
            .iter()
            .any(|p| matches!(p, l400_rpg_frontend::sql::QueryPart::Parameter(0)))
    );
    let I::FetchCursor { output, .. } = instructions[3].kind() else {
        panic!("fetch expected")
    };
    assert_eq!(output.targets()[0].name, "H1");
    assert_eq!(output.targets()[0].indicator.as_deref(), Some("H2"));
    assert_eq!(output.targets()[1].name, "H3");
}

#[test]
fn block_comments_separate_cobol_sql_terminators_and_preserve_plans() {
    let base = parse(SOURCE);
    for comment in [
        "/**/",
        "/* END-EXEC :UNKNOWN ; */",
        "/* outer /* inner */ tail */",
    ] {
        let input = SOURCE.replace("end-exec", &format!("{comment}EnD-ExEc"));
        let changed = parse(&input);
        assert_eq!(changed.hosts().len(), base.hosts().len());
        assert_eq!(changed.sql_program().statements().len(), 2);
        for (after, before) in changed
            .sql_program()
            .statements()
            .iter()
            .zip(base.sql_program().statements())
        {
            let schema = |hosts: &[l400_rpg_frontend::sql::Host]| {
                hosts
                    .iter()
                    .map(|h| (h.name.clone(), h.kind, h.indicator.clone()))
                    .collect::<Vec<_>>()
            };
            assert_eq!(schema(after.parameters()), schema(before.parameters()));
            assert_eq!(schema(after.targets()), schema(before.targets()));
            assert!(after.query().ends_with(comment));
        }
        assert!(
            changed
                .generated_source()
                .contains("add 0.02 to PRICE end-add")
        );
        assert!(!changed.generated_source().contains("EnD-ExEc"));
    }
}

#[test]
fn cobol_sql_terminators_require_boundaries_and_do_not_end_comments_or_literals() {
    for suffix in ["END-EXECUTE", "END-EXEC_1", "END-EXEC-NO"] {
        let source = SOURCE.replace("end-exec", suffix);
        assert!(CobolSqlProgram::precompile(&source, "CSQL").is_err());
    }
    let source = SOURCE.replace("end-exec", "/* unterminated END-EXEC");
    assert!(
        CobolSqlProgram::precompile(&source, "CSQL")
            .unwrap_err()
            .message
            .contains("Unterminated SQL comment")
    );
}
