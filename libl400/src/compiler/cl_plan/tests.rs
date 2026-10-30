use super::*;
#[test]
fn known_else_selects_exactly_one_branch_and_roundtrips_the_artifact() {
    for taken in [true, false] {
        let source = format!(
            "PGM\nIF COND(1 *EQ {}) THEN(SNDPGMMSG MSG('then'))\nELSE CMD(SNDPGMMSG MSG('else it''s é'))\nSNDPGMMSG MSG('after')\nENDPGM",
            if taken { 1 } else { 2 }
        );
        let plan = Plan::decode(&Plan::artifact(&source).unwrap()).unwrap();
        let mut context = Context {
            job: 42,
            cursor: 2,
            active: true,
            ..Context::default()
        };
        plan.execute(&mut context).unwrap();
        assert_eq!(
            context.messages,
            if taken {
                vec!["then", "after"]
            } else {
                vec!["else it's é", "after"]
            }
        );
        assert_eq!((context.job, context.cursor, context.active), (42, 2, true));
    }
}
#[test]
fn known_else_return_is_local_and_unselected_return_does_not_stop_the_plan() {
    for taken in [true, false] {
        let plan = Plan::compile(&format!("PGM\nIF COND(1 *EQ {}) THEN(SNDPGMMSG MSG('then'))\nELSE CMD(RETURN)\nSNDPGMMSG MSG('after')\nENDPGM", if taken { 1 } else { 2 })).unwrap();
        let mut context = Context::default();
        plan.execute(&mut context).unwrap();
        assert_eq!(
            context.messages,
            if taken { vec!["then", "after"] } else { vec![] }
        );
        Plan::compile("PGM\nSNDPGMMSG MSG('caller')\nENDPGM")
            .unwrap()
            .execute(&mut context)
            .unwrap();
        assert_eq!(context.messages.last(), Some(&"caller".to_string()));
    }
    let mut context = Context::default();
    Plan::compile("PGM\nIF COND(1 EQ 1) THEN(RETURN)\nELSE CMD(SNDPGMMSG MSG('not selected'))\nSNDPGMMSG MSG('not reached')\nENDPGM").unwrap().execute(&mut context).unwrap();
    assert!(context.messages.is_empty());
}
#[test]
fn known_else_sql_preserves_selected_error_and_never_replays_or_sends_unselected_sql() {
    for taken in [true, false] {
        let plan = Plan::compile(&format!("PGM\nIF COND(1 EQ {}) THEN(SNDPGMMSG MSG('then'))\nELSE CMD(RUNSQL SQL('one attempt'))\nSNDPGMMSG MSG('after')\nENDPGM", if taken { 1 } else { 2 })).unwrap();
        let mut context = Context {
            fail_sql: true,
            ..Context::default()
        };
        if taken {
            plan.execute(&mut context).unwrap();
            assert!(context.sql.is_empty());
            assert_eq!(context.messages, ["then", "after"]);
        } else {
            assert_eq!(
                plan.execute(&mut context),
                Err(("22012", "original SQL failure"))
            );
            assert_eq!(context.sql, ["one attempt"]);
            assert!(context.messages.is_empty());
        }
    }
}
#[test]
fn known_else_validates_unselected_and_unreachable_commands_before_artifact_creation() {
    for command in [
        "CALL PGM(APP/OTHER)",
        "RUNSQL SQL('')",
        "DO",
        "IF COND(1 EQ 1) THEN(RETURN)",
        "SNDPGMMSG MSG(&X)",
    ] {
        for prefix in ["", "RETURN\n"] {
            let source =
                format!("PGM\n{prefix}IF COND(1 EQ 1) THEN(RETURN)\nELSE CMD({command})\nENDPGM");
            assert!(Plan::artifact(&source).is_err(), "{source}");
        }
    }
}
#[test]
fn known_else_requires_an_immediately_preceding_unpaired_if() {
    for body in [
        "ELSE CMD(RETURN)",
        "IF COND(1 EQ 2) THEN(RETURN)\nSNDPGMMSG MSG('between')\nELSE CMD(RETURN)",
        "IF COND(1 EQ 2) THEN(RETURN)\nELSE CMD(RETURN)\nELSE CMD(RETURN)",
        "IF COND(1 EQ 2) THEN(RETURN)\nELSE",
        "IF COND(1 EQ 2) THEN(RETURN)\nELSE CMD()",
        "IF COND(1 EQ 2) THEN(RETURN)\nELSE CMD(RETURN) EXTRA(1)",
        "IF COND(1 EQ 2) THEN(RETURN)\nELSE CMD=RETURN",
        "IF COND(1 EQ 2) THEN(RETURN)\nELSE THEN(RETURN)",
        "IF COND(1 EQ 2) THEN(RETURN)\nELSE CMD(RETURN RETURN)",
    ] {
        assert!(
            Plan::compile(&format!("PGM\n{body}\nENDPGM")).is_err(),
            "{body}"
        );
    }
}
#[test]
fn known_else_ignores_comments_and_associates_with_the_last_adjacent_if() {
    let source = "PGM\nIF COND(1 EQ 2) THEN(RETURN)\nIF COND(1 EQ 1) THEN(SNDPGMMSG MSG('nearest'))\n/* comment only */\n\nelse cmd(SNDPGMMSG MSG('not selected'))\nIF COND(1 EQ 2) THEN(RETURN)\nELSE CMD(SNDPGMMSG MSG('second'))\nENDPGM";
    let mut context = Context::default();
    Plan::compile(source)
        .unwrap()
        .execute(&mut context)
        .unwrap();
    assert_eq!(context.messages, ["nearest", "second"]);
}
#[test]
fn known_else_budget_counts_both_control_and_commands_even_after_return() {
    let pair = "IF COND(1 EQ 1) THEN(RETURN)\nELSE CMD(SNDPGMMSG MSG('not selected'))\n";
    assert!(Plan::compile(&format!("PGM\n{}ENDPGM", pair.repeat(32))).is_ok());
    assert!(Plan::compile(&format!("PGM\n{}ENDPGM", pair.repeat(33))).is_err());
    assert!(Plan::compile(&format!("PGM\nRETURN\n{}ENDPGM", pair.repeat(32))).is_err());
}
#[test]
fn known_integer_if_selects_then_and_continues_without_touching_other_context() {
    for (condition, taken) in [
        ("1 *EQ 1", true),
        ("1 *EQ 2", false),
        ("1 *NE 1", false),
        ("1 *NE 2", true),
        ("-2 *LT 1", true),
        ("1 *LT 1", false),
        ("-2 *GT 1", false),
        ("2 *GT 1", true),
        ("2 *GE 2", true),
        ("1 *GE 2", false),
        ("2 *LE 1", false),
        ("1 *LE 2", true),
        ("+1 = 01", true),
        ("1 <> 1", false),
        ("1 < 2", true),
        ("2 > 1", true),
        ("1 <= 2", true),
        ("1 >= 2", false),
        ("1 EQ 1", true),
        ("1 NE 2", true),
        ("2 LT 1", false),
        ("2 GT 1", true),
        ("2 LE 1", false),
        ("9223372036854775807 GE -9223372036854775808", true),
    ] {
        let plan = Plan::compile(&format!("PGM\nIF COND({condition}) THEN(SNDPGMMSG MSG('then it''s é'))\nSNDPGMMSG MSG('next')\nENDPGM")).unwrap();
        let mut context = Context {
            job: 42,
            cursor: 2,
            active: true,
            ..Context::default()
        };
        plan.execute(&mut context).unwrap();
        assert_eq!(
            context.messages,
            if taken {
                vec!["then it's é", "next"]
            } else {
                vec!["next"]
            }
        );
        assert_eq!((context.job, context.cursor, context.active), (42, 2, true));
    }
}
#[test]
fn known_if_runs_sql_only_when_selected_and_preserves_the_original_error() {
    let mut context = Context {
        fail_sql: true,
        ..Context::default()
    };
    Plan::compile("PGM\nIF COND(1 *EQ 2) THEN(RUNSQL SQL('not sent'))\nENDPGM")
        .unwrap()
        .execute(&mut context)
        .unwrap();
    assert!(context.sql.is_empty());
    let selected = Plan::compile(
        "PGM\nIF COND(1 *EQ 1) THEN(RUNSQL SQL('one attempt'))\nSNDPGMMSG MSG('never')\nENDPGM",
    )
    .unwrap();
    assert_eq!(
        selected.execute(&mut context),
        Err(("22012", "original SQL failure"))
    );
    assert_eq!(context.sql, ["one attempt"]);
    assert!(context.messages.is_empty());
}
#[test]
fn known_if_return_is_local_and_only_returns_when_selected() {
    for taken in [true, false] {
        let plan = Plan::compile(&format!(
            "PGM\nIF COND(1 *EQ {}) THEN(RETURN)\nSNDPGMMSG MSG('continues')\nENDPGM",
            if taken { 1 } else { 2 }
        ))
        .unwrap();
        let mut context = Context::default();
        plan.execute(&mut context).unwrap();
        assert_eq!(
            context.messages,
            if taken { vec![] } else { vec!["continues"] }
        );
    }
}
#[test]
fn false_if_and_prior_return_do_not_hide_unsupported_then_or_later_source() {
    for statement in [
        "CALL PGM(APP/OTHER)",
        "IF COND(1 *EQ 1) THEN(RETURN)",
        "DO",
        "MONMSG MSGID(CPF0001)",
    ] {
        assert!(
            Plan::compile(&format!("PGM\nIF COND(1 *EQ 2) THEN({statement})\nENDPGM")).is_err()
        );
        assert!(
            Plan::compile(&format!(
                "PGM\nRETURN\nIF COND(1 *EQ 2) THEN({statement})\nENDPGM"
            ))
            .is_err()
        );
    }
}
#[test]
fn known_if_rejects_dynamic_noninteger_and_ambiguous_conditions() {
    for condition in [
        "&A *EQ 1",
        "1.0 *EQ 1",
        "'1' *EQ 1",
        "1 *EQ &B",
        "1 *UNKNOWN 1",
        "1 *EQ 1 *OR 2 *EQ 2",
        "(1 *EQ 1)",
        "1",
        "9223372036854775808 *EQ 1",
        "-9223372036854775809 *EQ 1",
    ] {
        assert!(
            Plan::compile(&format!("PGM\nIF COND({condition}) THEN(RETURN)\nENDPGM")).is_err(),
            "{condition}"
        );
    }
}
#[test]
fn known_if_requires_exact_named_fields_and_one_simple_then_command() {
    let mut context = Context::default();
    Plan::compile("PGM\nif THEN(SNDPGMMSG MSG('/*literal*/')) COND(1 eq 1)\nENDPGM")
        .unwrap()
        .execute(&mut context)
        .unwrap();
    assert_eq!(context.messages, ["/*literal*/"]);
    for line in [
        "IF COND(1 *EQ 1)",
        "IF THEN(RETURN)",
        "IF COND(1 *EQ 1) THEN(RETURN) EXTRA(1)",
        "IF COND(1 *EQ 1) COND(2 *EQ 2) THEN(RETURN)",
        "IF COND=1 THEN(RETURN)",
        "IF COND(1 *EQ 1) THEN()",
        "IF COND(1 *EQ 1) THEN(RETURN RETURN)",
        "ELSE CMD(RETURN)",
    ] {
        assert!(
            Plan::compile(&format!("PGM\n{line}\nENDPGM")).is_err(),
            "{line}"
        );
    }
}
#[test]
fn known_if_budget_counts_control_and_unselected_commands_before_effects() {
    let statement = "IF COND(1 *EQ 2) THEN(SNDPGMMSG MSG('not emitted'))\n";
    assert!(Plan::compile(&format!("PGM\n{}ENDPGM", statement.repeat(64))).is_ok());
    assert!(Plan::compile(&format!("PGM\n{}ENDPGM", statement.repeat(65))).is_err());
}
#[test]
fn return_stops_only_the_current_plan_and_preserves_the_borrowed_context() {
    let plan = Plan::compile("PGM\nRUNSQL SQL('first')\nRETURN\nRUNSQL SQL('not sent')\nSNDPGMMSG MSG('not emitted')\nENDPGM").unwrap();
    let mut context = Context {
        job: 42,
        cursor: 2,
        active: true,
        ..Context::default()
    };
    plan.execute(&mut context).unwrap();
    assert_eq!(context.sql, ["first"]);
    assert!(context.messages.is_empty());
    assert_eq!((context.job, context.cursor, context.active), (42, 2, true));
    Plan::compile("PGM\nSNDPGMMSG MSG('caller continues')\nENDPGM")
        .unwrap()
        .execute(&mut context)
        .unwrap();
    assert_eq!(context.messages, ["caller continues"]);
}
#[test]
fn return_at_entry_has_no_host_effects_and_accepts_no_parameters() {
    let plan = Plan::compile("PGM\nreturn /* local */\nRUNSQL SQL('not sent')\nENDPGM").unwrap();
    let mut context = Context {
        fail_sql: true,
        ..Context::default()
    };
    plan.execute(&mut context).unwrap();
    assert!(context.sql.is_empty() && context.messages.is_empty());
    for statement in ["RETURN 1", "RETURN VALUE(1)", "RETURN RTNVAL(&X)"] {
        assert!(Plan::compile(&format!("PGM\n{statement}\nENDPGM")).is_err());
    }
}
#[test]
fn return_does_not_skip_source_validation_or_static_operation_budget() {
    assert!(
        Plan::compile("PGM\nRUNSQL SQL('first')\nRETURN\nCALL PGM(APP/OTHER)\nENDPGM").is_err()
    );
    assert!(Plan::compile(&format!("PGM\n{}ENDPGM", "RETURN\n".repeat(128))).is_ok());
    assert!(Plan::compile(&format!("PGM\n{}ENDPGM", "RETURN\n".repeat(129))).is_err());
}
#[test]
fn integrated_artifact_requires_version_and_validates_every_statement() {
    let bytes = Plan::artifact("PGM\nSNDPGMMSG MSG('caller')\nENDPGM").unwrap();
    assert!(bytes.starts_with(b"L400CLJOB1\n"));
    let mut context = Context::default();
    Plan::decode(&bytes).unwrap().execute(&mut context).unwrap();
    assert_eq!(context.messages, ["caller"]);
    assert!(Plan::decode(b"PGM\nENDPGM").is_err());
    assert!(Plan::decode(b"L400CLJOB2\nPGM\nENDPGM").is_err());
    assert!(Plan::decode(b"L400CLJOB1\nPGM\nCALL PGM(X)\nENDPGM").is_err());
    assert!(Plan::decode(b"L400CLJOB1\n\xff").is_err());
}
#[derive(Default)]
struct Context {
    sql: Vec<String>,
    messages: Vec<String>,
    fail_sql: bool,
    fail_message: bool,
    job: u64,
    cursor: usize,
    active: bool,
}
impl Host for Context {
    type Error = (&'static str, &'static str);
    fn run_sql(&mut self, sql: &str) -> Result<(), Self::Error> {
        self.sql.push(sql.into());
        if self.fail_sql {
            Err(("22012", "original SQL failure"))
        } else {
            Ok(())
        }
    }
    fn send_message(&mut self, text: &str) -> Result<(), Self::Error> {
        if self.fail_message {
            return Err(("CPF9898", "message failed"));
        }
        self.messages.push(text.into());
        Ok(())
    }
}
#[test]
fn caller_context_and_literal_text_are_retained_without_implicit_transaction_end() {
    let p = Plan::compile(
        "PGM\nRUNSQL SQL('UPDATE t SET x=''O''''Brien&''')\nSNDPGMMSG MSG('done')\nENDPGM",
    )
    .unwrap();
    let mut h = Context {
        job: 42,
        cursor: 2,
        active: true,
        ..Context::default()
    };
    p.execute(&mut h).unwrap();
    assert_eq!(h.sql, ["UPDATE t SET x='O''Brien&'"]);
    assert_eq!(h.messages, ["done"]);
    assert_eq!((h.job, h.cursor, h.active), (42, 2, true));
}
#[test]
fn original_sql_failure_stops_before_message_and_is_not_replayed() {
    let p = Plan::compile("PGM\nRUNSQL SQL('SELECT 1/0')\nSNDPGMMSG MSG('never')\nENDPGM").unwrap();
    let mut h = Context {
        fail_sql: true,
        ..Context::default()
    };
    assert_eq!(p.execute(&mut h), Err(("22012", "original SQL failure")));
    assert_eq!(h.sql.len(), 1);
    assert!(h.messages.is_empty());
}
#[test]
fn message_failure_does_not_replay_or_undo_sql() {
    let p = Plan::compile(
        "PGM\nRUNSQL SQL('UPDATE t SET x=1')\nSNDPGMMSG MSG('done')\nRUNSQL SQL('never')\nENDPGM",
    )
    .unwrap();
    let mut h = Context {
        fail_message: true,
        active: true,
        ..Context::default()
    };
    assert_eq!(p.execute(&mut h), Err(("CPF9898", "message failed")));
    assert_eq!(h.sql, ["UPDATE t SET x=1"]);
    assert!(h.active);
}
#[test]
fn the_entire_source_is_validated_before_host_effects() {
    assert!(
        Plan::compile("PGM\nRUNSQL SQL('UPDATE t SET x=1')\nCALL PGM(QGPL/OTHER)\nENDPGM").is_err()
    );
}
#[test]
fn unsupported_dynamic_control_and_transaction_commands_remain_rejected() {
    for command in [
        "DCL VAR(&X) TYPE(*CHAR)",
        "RUNSQL SQL(&X)",
        "SNDPGMMSG MSG(&X)",
        "IF COND(1) THEN(DO)",
        "MONMSG MSGID(CPF0000)",
        "COMMIT",
        "ROLLBACK",
        "STRCMTCTL",
        "CALL PGM(QGPL/X)",
        "SBMJOB CMD(DSPLIBL)",
    ] {
        assert!(
            Plan::compile(&format!("PGM\n{command}\nENDPGM")).is_err(),
            "{command}"
        );
    }
}
#[test]
fn unsupported_parameters_and_duplicate_arguments_are_not_ignored() {
    for command in [
        "RUNSQL SQL('x') COMMIT(*NONE)",
        "RUNSQL SQL('x') SQL('y')",
        "SNDPGMMSG MSG('x') MSGTYPE(*ESCAPE)",
        "RUNSQL 'x'",
        "RUNSQL SQL='x'",
        "SNDPGMMSG MSG('x') EXTRA",
    ] {
        assert!(
            Plan::compile(&format!("PGM\n{command}\nENDPGM")).is_err(),
            "{command}"
        );
    }
}
#[test]
fn only_one_complete_character_literal_is_accepted() {
    for value in [
        "'', 'x'",
        "'a' 'b'",
        "'a' *CAT 'b'",
        "'unclosed",
        "\"double\"",
        "*",
    ] {
        assert!(
            Plan::compile(&format!("PGM\nRUNSQL SQL({value})\nENDPGM")).is_err(),
            "{value}"
        );
    }
}
#[test]
fn framing_cannot_hide_code_or_program_parameters() {
    for source in [
        "RUNSQL SQL('x')",
        "PGM",
        "ENDPGM",
        "PGM PARM(&X)\nENDPGM",
        "PGM\nENDPGM\nRUNSQL SQL('x')",
        "PGM\nPGM\nENDPGM",
        "PGM\nENDPGM\nENDPGM",
    ] {
        assert!(Plan::compile(source).is_err(), "{source}");
    }
}
#[test]
fn comments_case_utf8_and_quoted_comment_markers_use_shared_grammar() {
    let p = Plan::compile("/* start */ pgm\n/* comment\ncontinued */ runsQl SQL('/*é*/')\nsndpgmmsg MSG('l''été')\nendpgm /* end */").unwrap();
    let mut h = Context::default();
    p.execute(&mut h).unwrap();
    assert_eq!(h.sql, ["/*é*/"]);
    assert_eq!(h.messages, ["l'été"]);
}
#[test]
fn capacities_are_bytes_and_checked_before_execution() {
    assert!(Plan::compile(&format!("PGM\nRUNSQL SQL('{}')\nENDPGM", "é".repeat(2501))).is_err());
    assert!(Plan::compile(&format!("PGM\nRUNSQL SQL('{}')\nENDPGM", "x".repeat(5000))).is_ok());
    assert!(
        Plan::compile(&format!(
            "PGM\n{}ENDPGM",
            "SNDPGMMSG MSG('x')\n".repeat(129)
        ))
        .is_err()
    );
    assert!(
        Plan::compile(&format!(
            "PGM\n{}ENDPGM",
            "SNDPGMMSG MSG('x')\n".repeat(128)
        ))
        .is_ok()
    );
    assert!(Plan::compile(&" ".repeat(65537)).is_err());
    assert!(Plan::compile("PGM\n/* \0 */\nENDPGM").is_err());
}
#[test]
fn empty_program_has_no_host_effects_but_empty_sql_is_rejected() {
    let p = Plan::compile("PGM\nENDPGM").unwrap();
    let mut h = Context::default();
    p.execute(&mut h).unwrap();
    assert!(h.sql.is_empty() && h.messages.is_empty());
    assert!(Plan::compile("PGM\nRUNSQL SQL('')\nENDPGM").is_err());
}
