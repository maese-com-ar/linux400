use l400_rpg_frontend::{
    Program,
    sql::{HostType, Mode, SqlProgram},
};
use std::collections::BTreeMap;
const DECL: &str = "**free\ndcl-s Id char(10) inz('A1');\ndcl-s Text char(8) inz('Keep');\ndcl-s Price packed(8:2) inz(12.50);\ndcl-s Flag ind;\ndcl-s Mark int(5) inz(-1);\n";
fn sql(body: &str) -> SqlProgram {
    SqlProgram::precompile(&format!("{DECL}{body}")).unwrap()
}
fn row(cells: &[Option<&str>]) -> Vec<Option<String>> {
    cells.iter().map(|x| x.map(str::to_string)).collect()
}
#[test]
fn select_host_precompilation_preserves_sql_and_emits_typed_positional_parameters() {
    let p = sql(
        "exec sql select name,price into :Text,:Price :Mark from fixture where id=:Id and price>:Price:Mark;",
    );
    let plans = p.statements();
    let plan = plans[0];
    assert_eq!(plan.mode(), Mode::SelectInto);
    assert_eq!(plan.targets().len(), 2);
    assert_eq!(plan.parameters().len(), 2);
    assert!(plan.query().contains("($1::text)"));
    assert!(plan.query().contains("($2::text)::numeric"));
    assert!(!plan.query().contains("into :"));
    assert!(plan.query().contains("from fixture"));
    let f = p.host_frame(&BTreeMap::new()).unwrap();
    let bound = plan.bind(&f).unwrap();
    assert_eq!(bound.parameters[0].text.as_deref(), Some("A1        "));
    assert_eq!(bound.parameters[1].text, None);
    assert_eq!(
        bound.parameters[1].kind,
        HostType::Decimal {
            precision: 8,
            scale: 2
        }
    );
}
#[test]
fn dml_inputs_repeat_by_occurrence_and_never_interpolate_host_values() {
    let p = sql(
        "exec sql insert into fixture values(:Text,:Text,:Flag,:Mark); exec sql update fixture set price=:Price where id=:Id; exec sql delete from fixture where id=:Id;",
    );
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    f.set("Text", "x';--").unwrap();
    let plans = p.statements();
    let bound = plans[0].bind(&f).unwrap();
    assert_eq!(bound.parameters.len(), 4);
    assert!(!bound.query.contains("x';--"));
    assert!(bound.query.contains("($3::text)::boolean"));
    assert!(bound.query.contains("($4::text)::smallint"));
    assert_eq!(bound.parameters[0].text, bound.parameters[1].text);
    assert_eq!(bound.parameters[2].text.as_deref(), Some("false"));
    assert_eq!(plans[1].mode(), Mode::Update);
    assert_eq!(plans[2].mode(), Mode::Delete);
    assert!(plans[1].apply_row(&mut f, &[]).is_err());
}
#[test]
fn markers_inside_sql_quotes_comments_casts_and_dollar_quotes_are_not_hosts() {
    let p = sql(
        r#"exec sql select ':No;Host' || E'it\'s :No;' || $tag$:No;$tag$ || "x:No"
      /* outer /* :Missing */ :Missing */ into :Text from fixture
      -- :Missing;
      where id=:Id::text;"#,
    );
    let plans = p.statements();
    let plan = plans[0];
    assert_eq!(plan.parameters().len(), 1);
    assert!(plan.query().contains("$tag$:No;$tag$"));
    assert!(plan.query().contains("($1::text)::text"));
    assert!(plan.query().contains("-- :Missing;"));
}
#[test]
fn null_result_preserves_host_and_nonnull_result_clears_signed_indicator() {
    let p = sql(
        "Price=99.99; exec sql select name,price into :Text,:Price indicator :Mark from fixture;",
    );
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    assert_eq!(f.text("Price").unwrap(), "12.50"); // No RPG body execution.
    let plans = p.statements();
    plans[0]
        .apply_row(&mut f, &row(&[Some("New"), None]))
        .unwrap();
    assert_eq!(f.text("Text").unwrap(), "New     ");
    assert_eq!(f.text("Price").unwrap(), "12.50");
    assert_eq!(f.text("Mark").unwrap(), "-1");
    plans[0]
        .apply_row(&mut f, &row(&[Some("<NULL>"), Some("1.2")]))
        .unwrap();
    assert_eq!(f.text("Text").unwrap(), "<NULL>  ");
    assert_eq!(f.text("Price").unwrap(), "1.20");
    assert_eq!(f.text("Mark").unwrap(), "0");
    let bound = sql("exec sql insert into fixture values(:Price :Mark);");
    for indicator in ["-32768", "-1", "0", "20"] {
        f.set("Mark", indicator).unwrap();
        let value = bound.statements()[0].bind(&f).unwrap();
        assert_eq!(
            value.parameters[0].text.is_none(),
            indicator.starts_with('-')
        );
    }
}
#[test]
fn failed_result_binding_never_partially_updates_hosts_or_indicators() {
    let p = sql("exec sql select name,price into :Text,:Price :Mark from fixture;");
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let plans = p.statements();
    for cells in [
        row(&[None, Some("1.20")]),
        row(&[Some("Changed"), Some("1.234")]),
        row(&[Some("Changed"), Some("9999999.00")]),
        row(&[Some("too long for host"), None]),
        row(&[Some("Changed")]),
    ] {
        assert!(plans[0].apply_row(&mut f, &cells).is_err());
        assert_eq!(f.text("Text").unwrap(), "Keep    ");
        assert_eq!(f.text("Price").unwrap(), "12.50");
        assert_eq!(f.text("Mark").unwrap(), "-1");
    }
}
#[test]
fn postgres_text_conversion_is_exact_bounded_and_distinguishes_empty_from_null() {
    let p = sql("exec sql select text,price,flag,id into :Text,:Price,:Flag,:Mark from fixture;");
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let plans = p.statements();
    plans[0]
        .apply_row(
            &mut f,
            &row(&[Some(""), Some("-0.00"), Some("t"), Some("-32768")]),
        )
        .unwrap();
    assert_eq!(f.text("Text").unwrap(), "        ");
    assert_eq!(f.text("Price").unwrap(), "0.00");
    assert_eq!(f.text("Flag").unwrap(), "*ON");
    assert_eq!(f.text("Mark").unwrap(), "-32768");
    for value in ["NaN", "Infinity", "1e2", "+1.20", "1.", "1.234", ""] {
        assert!(
            plans[0]
                .apply_row(
                    &mut f,
                    &row(&[Some("ok"), Some(value), Some("f"), Some("0")])
                )
                .is_err()
        );
    }
    assert!(
        plans[0]
            .apply_row(
                &mut f,
                &row(&[Some("é"), Some("1.20"), Some("f"), Some("0")])
            )
            .is_err()
    );
    assert_eq!(f.text("Flag").unwrap(), "*ON");
}
#[test]
fn frame_types_are_checked_and_native_execution_does_not_accept_sql_sources() {
    let source =
        format!("{DECL}exec sql select name into :Text from fixture where price=:Price :Mark;");
    assert!(Program::compile(&source).is_err());
    let p = SqlProgram::precompile(&source).unwrap();
    let other = SqlProgram::precompile(&source.replace("char(8)", "char(9)")).unwrap();
    let mut wrong = other.host_frame(&BTreeMap::new()).unwrap();
    let plans = p.statements();
    assert!(
        plans[0]
            .apply_row(&mut wrong, &row(&[Some("abc")]))
            .is_err()
    );
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    assert!(f.set("Mark", "32768").is_err());
    assert_eq!(f.text("Mark").unwrap(), "-1");
}
#[test]
fn unsupported_statements_unknown_hosts_and_ambiguous_output_roles_fail_explicitly() {
    for body in [
        "exec sql select price from fixture;",
        "exec sql select price into wrong from fixture;",
        "exec sql select price into :Price :Flag from fixture;",
        "exec sql select price into :Missing from fixture;",
        "exec sql select price,name into :Price:Mark,:Text:Mark from fixture;",
        "exec sql select n into :Mark:Mark from fixture;",
        "exec sql select price into :Price from fixture where x=$1;",
        "exec sql fetch next from c into :Text;",
        "exec sql commit and chain;",
        "exec sql begin atomic;",
        "exec sql insert into fixture values(:Text) returning id;",
        "exec sql select 'unterminated;",
        "exec sql select $$unterminated;",
        "exec sql select /* bad;",
        "exec sql select U&'unsupported' into :Text;",
        "exec sql select name into :Text from fixture",
    ] {
        assert!(
            SqlProgram::precompile(&format!("{DECL}{body}")).is_err(),
            "{body}"
        );
    }
    assert!(SqlProgram::precompile(DECL).is_err());
    assert!(
        SqlProgram::precompile(
            "**free\ndcl-ds R qualified; A char(1); end-ds; exec sql select :R.A.B into :R.A;"
        )
        .is_err()
    );
}
#[test]
fn host_diagnostics_keep_source_position_and_keyword_host_names_are_unambiguous() {
    let error =
        SqlProgram::precompile("**free\ndcl-s N int(5);\nexec sql select :Missing into :N;\n")
            .unwrap_err();
    assert_eq!((error.line, error.column), (3, 17));
    let p = SqlProgram::precompile(
        "**free\ndcl-s From int(5);\ndcl-s Into int(5);\nexec sql select :From into :Into;",
    )
    .unwrap();
    assert_eq!(p.statements()[0].parameters()[0].name, "FROM");
    assert_eq!(p.statements()[0].targets()[0].name, "INTO");
}
#[test]
fn sql_source_statement_parameter_and_nesting_limits_are_enforced() {
    let declaration = "**free\ndcl-s N int(5);\n";
    assert!(
        SqlProgram::precompile(&format!(
            "{declaration}{}",
            "exec sql update t set a=:N;".repeat(257)
        ))
        .is_err()
    );
    assert!(
        SqlProgram::precompile(&format!(
            "{declaration}exec sql insert into t values({});",
            vec![":N"; 257].join(",")
        ))
        .is_err()
    );
    assert!(
        SqlProgram::precompile(&format!(
            "{declaration}exec sql select {}1{} into :N;",
            "(".repeat(65),
            ")".repeat(65)
        ))
        .is_err()
    );
    assert!(
        SqlProgram::precompile(&format!(
            "{declaration}exec sql select {}1{} into :N;",
            "/*".repeat(33),
            "*/".repeat(33)
        ))
        .is_err()
    );
}
#[test]
fn signed_int5_supports_null_indicators_without_conflating_boolean_ind() {
    let p = Program::compile("**free\ndcl-s N int(5) inz(-32768); N+=1;").unwrap();
    assert_eq!(
        p.execute(&BTreeMap::new()).unwrap().text("N").unwrap(),
        "-32767"
    );
    for value in ["32768", "-32769", "01", "-0", "1.0"] {
        assert!(
            p.execute(&BTreeMap::from([("N".into(), value.into())]))
                .is_err()
        );
    }
    for body in [
        "dcl-s N int(5) inz(32768);",
        "dcl-s N int(10);",
        "dcl-s N int(5);N=1.1;",
    ] {
        let p = Program::compile(&format!("**free\n{body}"));
        assert!(p.is_err() || p.unwrap().execute(&BTreeMap::new()).is_err());
    }
}

#[test]
fn explicitly_synthetic_result_row_binds_into_real_sdk_record_without_sql_execution() {
    use l400_format_bindings::{Kind, RecordBinding};
    let source = "**free\ndcl-ds Row qualified;\nID char(10);\nPRICE packed(8:2) inz(12.50);\nend-ds;\ndcl-s PriceNull int(5);\nexec sql select id,price into :Row.ID,:Row.PRICE :PriceNull from fixture;";
    let p = SqlProgram::precompile(source).unwrap();
    let binding=RecordBinding::compile(Kind::Printer,"     A          R ROW\n     A            ID            10A     1  1\n     A            PRICE          8S 2   1 12","ROW").unwrap();
    let adapter = p.bind_record("ROW", &binding).unwrap();
    let mut frame = p.host_frame(&BTreeMap::new()).unwrap();
    p.statements()[0]
        .apply_row(&mut frame, &row(&[Some("A2"), None]))
        .unwrap();
    let values = binding
        .decode(&frame.encode_record(&adapter).unwrap())
        .unwrap();
    assert_eq!(values["ID"], "A2        ");
    assert_eq!(values["PRICE"], "12.50");
    assert_eq!(frame.text("PriceNull").unwrap(), "-1");
}

#[test]
fn sql_cli_reports_precompilation_only_and_returns_no_partial_plan_on_error() {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    fn run(args: &[&str], source: &str) -> std::process::Output {
        let mut child = Command::new(env!("CARGO_BIN_EXE_rpg-sql-plan"))
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(source.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    }
    let output = run(&[], include_str!("../examples/sql_hosts.rpgle"));
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("PRECOMPILE ONLY"));
    assert!(text.contains("execution is not connected"));
    assert!(text.contains("SelectInto"));
    for (args, source) in [
        (vec!["--unknown"], "".into()),
        (vec![], format!("{DECL}exec sql commit and chain;")),
        (vec![], " ".repeat(65537)),
    ] {
        let out = run(&args, &source);
        assert_eq!(out.status.code(), Some(2));
        assert!(out.stdout.is_empty());
    }
}
