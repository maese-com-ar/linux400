use super::*;
#[test]
fn known_while_pretests_and_updates_local_values_before_each_iteration() {
    for count in [0, 3] {
        let source = format!(
            "PGM\nDCL VAR(&I) TYPE(*INT)\nDOWHILE COND(&I LT {count})\nSNDPGMMSG MSG('iteration')\nCHGVAR VAR(&I) VALUE(&I + 1)\nENDDO\nIF COND(&I EQ {count}) THEN(SNDPGMMSG MSG('done'))\nENDPGM"
        );
        let mut context = Context::default();
        Plan::decode(&Plan::artifact(&source).unwrap())
            .unwrap()
            .execute(&mut context)
            .unwrap();
        let mut expected = vec!["iteration"; count];
        expected.push("done");
        assert_eq!(context.messages, expected);
    }
}
#[test]
fn known_while_nested_loops_preserve_order_and_independent_group_associations() {
    let source = "PGM\nDCL VAR(&I) TYPE(*INT)\nDCL VAR(&J) TYPE(*INT)\nDOWHILE COND(&I LT 2)\nSNDPGMMSG MSG('outer')\nCHGVAR VAR(&J) VALUE(0)\nDOWHILE COND(&J LT 2)\nSNDPGMMSG MSG('inner')\nCHGVAR VAR(&J) VALUE(&J + 1)\nENDDO\nCHGVAR VAR(&I) VALUE(&I + 1)\nENDDO\nIF COND(&I EQ 2 *AND &J EQ 2) THEN(SNDPGMMSG MSG('done'))\nENDPGM";
    let mut context = Context::default();
    Plan::compile(source)
        .unwrap()
        .execute(&mut context)
        .unwrap();
    assert_eq!(
        context.messages,
        ["outer", "inner", "inner", "outer", "inner", "inner", "done"]
    );
}
#[test]
fn known_while_can_be_an_if_command_and_inactive_true_loops_do_not_iterate() {
    let source = "PGM\nDCL VAR(&I) TYPE(*INT)\nIF COND(&I EQ 0) THEN(DOWHILE COND(&I LT 2))\nSNDPGMMSG MSG('selected')\nCHGVAR VAR(&I) VALUE(&I + 1)\nENDDO\nELSE CMD(SNDPGMMSG MSG('wrong'))\nIF COND(1 EQ 2) THEN(DOWHILE COND(1 EQ 1))\nCHGVAR VAR(&I) VALUE(99)\nENDDO\nIF COND(&I EQ 2) THEN(SNDPGMMSG MSG('unchanged'))\nENDPGM";
    let mut context = Context::default();
    Plan::compile(source)
        .unwrap()
        .execute(&mut context)
        .unwrap();
    assert_eq!(context.messages, ["selected", "selected", "unchanged"]);
}
#[test]
fn known_while_return_leaves_the_plan_without_another_iteration_or_caller_cleanup() {
    let source = "PGM\nDOWHILE COND(1 EQ 1)\nSNDPGMMSG MSG('once')\nRETURN\nENDDO\nRUNSQL SQL('not reached')\nENDPGM";
    let mut context = Context {
        job: 42,
        cursor: 2,
        active: true,
        fail_sql: true,
        ..Context::default()
    };
    Plan::compile(source)
        .unwrap()
        .execute(&mut context)
        .unwrap();
    Plan::compile("PGM\nSNDPGMMSG MSG('caller')\nENDPGM")
        .unwrap()
        .execute(&mut context)
        .unwrap();
    assert_eq!(context.messages, ["once", "caller"]);
    assert!(context.sql.is_empty());
    assert_eq!((context.job, context.cursor, context.active), (42, 2, true));
}
#[test]
fn known_while_sql_iterations_are_explicit_and_errors_stop_without_replay() {
    let source = "PGM\nDCL VAR(&I) TYPE(*INT)\nDOWHILE COND(&I LT 3)\nRUNSQL SQL('one per iteration')\nCHGVAR VAR(&I) VALUE(&I + 1)\nENDDO\nENDPGM";
    let plan = Plan::compile(source).unwrap();
    let mut context = Context {
        fail_sql: true,
        ..Context::default()
    };
    assert_eq!(
        plan.execute(&mut context),
        Err(("22012", "original SQL failure"))
    );
    assert_eq!(context.sql, ["one per iteration"]);
    let mut context = Context::default();
    plan.execute(&mut context).unwrap();
    assert_eq!(
        context.sql,
        [
            "one per iteration",
            "one per iteration",
            "one per iteration"
        ]
    );
}
#[test]
fn known_while_rejects_malformed_conditions_delimiters_and_cross_level_else() {
    for body in [
        "DOWHILE\nENDDO",
        "DOWHILE COND(1 EQ 1)",
        "DOWHILE COND(1 EQ 2) EXTRA(1)\nENDDO",
        "DOWHILE COND=0\nENDDO",
        "DOWHILE COND(&MISSING EQ 0)\nENDDO",
        "DOWHILE COND(1 EQ 2)\nIF COND(1 EQ 1) THEN(RETURN)\nENDDO\nELSE CMD(RETURN)",
    ] {
        assert!(
            Plan::compile(&format!("PGM\n{body}\nENDPGM")).is_err(),
            "{body}"
        );
    }
}
#[test]
fn known_while_validates_zero_iteration_and_unreachable_source_before_publication() {
    for body in [
        "DOWHILE COND(1 EQ 2)\nCALL PGM(APP/OTHER)\nENDDO",
        "RETURN\nDOWHILE COND(1 EQ 2)\nRUNSQL SQL('')\nENDDO",
        "IF COND(1 EQ 2) THEN(DOWHILE COND(1 EQ 1))\nMONMSG MSGID(CPF0001)\nENDDO",
    ] {
        assert!(Plan::artifact(&format!("PGM\n{body}\nENDPGM")).is_err());
    }
}
#[test]
fn known_while_charges_repeated_preparation_and_bounds_depth_before_any_effect() {
    for (count, valid) in [(42, true), (43, false)] {
        let source = format!(
            "PGM\nDCL VAR(&I) TYPE(*INT)\nDOWHILE COND(&I LT {count})\nCHGVAR VAR(&I) VALUE(&I + 1)\nENDDO\nENDPGM"
        );
        assert_eq!(Plan::compile(&source).is_ok(), valid);
    }
    assert!(
        Plan::artifact("PGM\nDOWHILE COND(1 EQ 1)\nSNDPGMMSG MSG('never emitted')\nENDDO\nENDPGM")
            .is_err()
    );
    for (depth, valid) in [(16, true), (17, false)] {
        let source = format!(
            "PGM\n{}SNDPGMMSG MSG('not emitted')\n{}ENDPGM",
            "DOWHILE COND(1 EQ 2)\n".repeat(depth),
            "ENDDO\n".repeat(depth)
        );
        assert_eq!(Plan::compile(&source).is_ok(), valid);
    }
}
#[test]
fn known_while_rejects_known_overflow_before_constructing_the_artifact() {
    let source = "PGM\nDCL VAR(&I) TYPE(*INT) LEN(2) VALUE(32766)\nDOWHILE COND(&I LT 32768)\nSNDPGMMSG MSG('not emitted before validation')\nCHGVAR VAR(&I) VALUE(&I + 1)\nENDDO\nENDPGM";
    assert!(Plan::artifact(source).is_err());
}
#[test]
fn known_arithmetic_obeys_precedence_groups_and_signed_unary_operators() {
    for (value, expected) in [
        ("2 + 3 * 4", 14),
        ("(2 + 3) * 4", 20),
        ("8 - 3 - 2", 3),
        ("- (2 + 3) * + 4", -20),
        ("-4 * -3 + 1", 13),
        ("+ (7 - 2)", 5),
    ] {
        let source = format!(
            "PGM\nDCL VAR(&N) TYPE(*INT)\nCHGVAR VAR(&N) VALUE({value})\nIF COND(&N EQ {expected}) THEN(SNDPGMMSG MSG('matched'))\nENDPGM"
        );
        let mut context = Context::default();
        Plan::compile(&source)
            .unwrap()
            .execute(&mut context)
            .unwrap();
        assert_eq!(context.messages, ["matched"], "{value}");
    }
}
#[test]
fn known_arithmetic_reads_local_values_and_only_selected_assignments_update_them() {
    let source = "PGM\nDCL VAR(&N) TYPE(*INT) VALUE(3)\nDCL VAR(&S) TYPE(*INT) LEN(2) VALUE(2)\nCHGVAR VAR(&N) VALUE(&N * &S + 1)\nIF COND(&N EQ 7) THEN(CHGVAR VAR(&N) VALUE(&N + 1))\nELSE CMD(CHGVAR VAR(&N) VALUE(&N + 100))\nIF COND(&N EQ 8) THEN(SNDPGMMSG MSG('selected'))\nENDPGM";
    let mut context = Context::default();
    Plan::decode(&Plan::artifact(source).unwrap())
        .unwrap()
        .execute(&mut context)
        .unwrap();
    assert_eq!(context.messages, ["selected"]);
}
#[test]
fn known_arithmetic_checks_each_int32_intermediate_and_the_final_target_width() {
    for (length, value) in [
        (2, "30000 + 30000 - 30000"),
        (2, "- 32768"),
        (4, "-2147483648 + 1"),
        (4, "2147483647 - 1"),
    ] {
        assert!(
            Plan::compile(&format!(
                "PGM\nDCL VAR(&N) TYPE(*INT) LEN({length})\nCHGVAR VAR(&N) VALUE({value})\nENDPGM"
            ))
            .is_ok()
        );
    }
    for (length, value) in [
        (2, "32767 + 1"),
        (2, "-32768 - 1"),
        (4, "2147483647 + 1"),
        (4, "-2147483648 - 1"),
        (4, "- -2147483648"),
        (4, "50000 * 50000"),
        (4, "2147483647 + 1 - 1"),
    ] {
        assert!(
            Plan::artifact(&format!(
                "PGM\nDCL VAR(&N) TYPE(*INT) LEN({length})\nCHGVAR VAR(&N) VALUE({value})\nENDPGM"
            ))
            .is_err(),
            "{value}"
        );
    }
}
#[test]
fn known_arithmetic_rejects_unsupported_operations_and_syntax_before_artifact_creation() {
    for value in [
        "1 / 2",
        "2 ** 3",
        "1.0 + 2",
        "'1' + 2",
        "1 +",
        "* 2",
        "1 2",
        "%BIN('x')",
        "1 * (2 / 0)",
        "1 + ()",
    ] {
        assert!(
            Plan::artifact(&format!(
                "PGM\nDCL VAR(&N) TYPE(*INT)\nCHGVAR VAR(&N) VALUE({value})\nENDPGM"
            ))
            .is_err(),
            "{value}"
        );
    }
}
#[test]
fn known_arithmetic_does_not_hide_unknown_or_narrow_operands_behind_zero() {
    for value in ["0 * &MISSING", "0 * &BIG", "&BIG - &BIG"] {
        let source = format!(
            "PGM\nDCL VAR(&N) TYPE(*INT) LEN(2)\nDCL VAR(&BIG) TYPE(*INT)\nCHGVAR VAR(&N) VALUE({value})\nENDPGM"
        );
        assert!(Plan::compile(&source).is_err(), "{value}");
    }
}
#[test]
fn known_arithmetic_validates_inactive_and_unreachable_assignments() {
    for prefix in ["IF COND(1 EQ 2) THEN", "RETURN\nIF COND(1 EQ 1) THEN"] {
        let source = format!(
            "PGM\nDCL VAR(&N) TYPE(*INT)\n{prefix}(CHGVAR VAR(&N) VALUE(2147483647 + 1))\nENDPGM"
        );
        assert!(Plan::artifact(&source).is_err());
    }
}
#[test]
fn known_arithmetic_bounds_depth_and_total_expression_work() {
    for (value, valid) in [
        (format!("{}1{}", "(".repeat(32), ")".repeat(32)), true),
        (format!("{}1{}", "(".repeat(33), ")".repeat(33)), false),
        (format!("{}1", "+ ".repeat(32)), true),
        (format!("{}1", "+ ".repeat(33)), false),
        (
            std::iter::repeat_n("1", 128)
                .collect::<Vec<_>>()
                .join(" + "),
            true,
        ),
        (
            std::iter::repeat_n("1", 129)
                .collect::<Vec<_>>()
                .join(" + "),
            false,
        ),
    ] {
        assert_eq!(
            Plan::compile(&format!(
                "PGM\nDCL VAR(&N) TYPE(*INT)\nCHGVAR VAR(&N) VALUE({value})\nENDPGM"
            ))
            .is_ok(),
            valid
        );
    }
}
#[test]
fn known_arithmetic_preserves_sql_errors_and_the_single_borrowed_host() {
    let source = "PGM\nDCL VAR(&N) TYPE(*INT) VALUE(2)\nCHGVAR VAR(&N) VALUE(&N * 3 + 1)\nIF COND(&N EQ 7) THEN(RUNSQL SQL('one attempt'))\nSNDPGMMSG MSG('not reached')\nENDPGM";
    let mut context = Context {
        job: 42,
        cursor: 2,
        active: true,
        fail_sql: true,
        ..Context::default()
    };
    assert_eq!(
        Plan::compile(source).unwrap().execute(&mut context),
        Err(("22012", "original SQL failure"))
    );
    assert_eq!(context.sql, ["one attempt"]);
    assert!(context.messages.is_empty());
    assert_eq!((context.job, context.cursor, context.active), (42, 2, true));
}
#[test]
fn known_int_declarations_use_signed_widths_and_zero_defaults_in_conditions() {
    for (declarations, condition) in [
        ("DCL VAR(&N) TYPE(*INT)", "&N EQ 0"),
        (
            "DCL VAR(&N) TYPE(*INT) LEN(2) VALUE(-32768)",
            "&N EQ -32768",
        ),
        ("DCL VAR(&N) TYPE(*INT) LEN(2) VALUE(32767)", "&N EQ 32767"),
        (
            "DCL VAR(&N) TYPE(*INT) VALUE(-2147483648)",
            "&N EQ -2147483648",
        ),
        (
            "DCL TYPE(*INT) VALUE(2147483647) VAR(&N) LEN(4)",
            "&N EQ 2147483647",
        ),
        ("DCL VAR(&ABCDEFGHIJ) TYPE(*INT)", "&abcdefghij EQ 0"),
    ] {
        let source = format!(
            "PGM\n{declarations}\nIF COND({condition}) THEN(SNDPGMMSG MSG('matched'))\nENDPGM"
        );
        let mut context = Context::default();
        Plan::decode(&Plan::artifact(&source).unwrap())
            .unwrap()
            .execute(&mut context)
            .unwrap();
        assert_eq!(context.messages, ["matched"]);
    }
}
#[test]
fn known_int_change_and_widening_copy_feed_later_logic_in_one_local_environment() {
    let source = "PGM\nDCL VAR(&SMALL) TYPE(*INT) LEN(2) VALUE(-4)\nDCL VAR(&BIG) TYPE(*INT)\nCHGVAR VAR(&BIG) VALUE(&SMALL)\nCHGVAR VALUE(9) VAR(&small)\nIF COND(&BIG EQ -4 *AND &SMALL EQ 9) THEN(SNDPGMMSG MSG('copied by value'))\nCHGVAR VAR(&BIG) VALUE(&BIG)\nENDPGM";
    let mut context = Context::default();
    Plan::compile(source)
        .unwrap()
        .execute(&mut context)
        .unwrap();
    assert_eq!(context.messages, ["copied by value"]);
}
#[test]
fn known_int_assignments_follow_selected_simple_and_group_branches() {
    let source = "PGM\nDCL VAR(&N) TYPE(*INT) VALUE(1)\nIF COND(&N EQ 1) THEN(CHGVAR VAR(&N) VALUE(2))\nELSE CMD(CHGVAR VAR(&N) VALUE(99))\nIF COND(&N EQ 2) THEN(DO)\nCHGVAR VAR(&N) VALUE(3)\nIF COND(&N EQ 3) THEN(SNDPGMMSG MSG('inside'))\nENDDO\nELSE CMD(DO)\nCHGVAR VAR(&N) VALUE(100)\nENDDO\nIF COND(&N EQ 3) THEN(SNDPGMMSG MSG('outside'))\nENDPGM";
    let mut context = Context::default();
    Plan::compile(source)
        .unwrap()
        .execute(&mut context)
        .unwrap();
    assert_eq!(context.messages, ["inside", "outside"]);
    let source = "PGM\nDCL VAR(&N) TYPE(*INT) LEN(2)\nIF COND(1 EQ 2) THEN(CHGVAR VAR(&N) VALUE(32767))\nELSE CMD(CHGVAR VAR(&N) VALUE(-32768))\nIF COND(&N EQ -32768) THEN(SNDPGMMSG MSG('false alternative'))\nENDPGM";
    Plan::decode(&Plan::artifact(source).unwrap())
        .unwrap()
        .execute(&mut context)
        .unwrap();
    assert_eq!(context.messages, ["inside", "outside", "false alternative"]);
}
#[test]
fn known_int_bindings_are_local_and_return_and_sql_errors_keep_the_host_unchanged() {
    let source = "PGM\nDCL VAR(&N) TYPE(*INT)\nIF COND(&N EQ 0) THEN(SNDPGMMSG MSG('fresh'))\nCHGVAR VAR(&N) VALUE(1)\nIF COND(&N EQ 1) THEN(RETURN)\nRUNSQL SQL('not reached')\nENDPGM";
    let mut context = Context {
        job: 42,
        cursor: 2,
        active: true,
        fail_sql: true,
        ..Context::default()
    };
    let plan = Plan::compile(source).unwrap();
    plan.execute(&mut context).unwrap();
    plan.execute(&mut context).unwrap();
    assert_eq!(context.messages, ["fresh", "fresh"]);
    assert!(context.sql.is_empty());
    assert_eq!((context.job, context.cursor, context.active), (42, 2, true));
    let failure = Plan::compile("PGM\nDCL VAR(&N) TYPE(*INT) VALUE(1)\nIF COND(&N EQ 1) THEN(RUNSQL SQL('one attempt'))\nENDPGM").unwrap();
    assert_eq!(
        failure.execute(&mut context),
        Err(("22012", "original SQL failure"))
    );
    assert_eq!(context.sql, ["one attempt"]);
}
#[test]
fn known_int_rejects_unsupported_declarations_placement_names_and_duplicates() {
    for body in [
        "DCL VAR(&N) TYPE(*INT) LEN(8)",
        "DCL VAR(&N) TYPE(*INT) LEN(1)",
        "DCL VAR(&N) TYPE(*UINT)",
        "DCL VAR(&N) TYPE(*DEC)",
        "DCL VAR(&N) TYPE(*INT) LEN(2) VALUE(32768)",
        "DCL VAR(&N) TYPE(*INT) LEN(2) VALUE(-32769)",
        "DCL VAR(&N) TYPE(*INT) VALUE(2147483648)",
        "DCL VAR(&N) TYPE(*INT) VALUE(-2147483649)",
        "DCL VAR(&N) TYPE(*INT) VALUE(&OTHER)",
        "DCL VAR(&N) TYPE(*INT) VALUE(1.0)",
        "DCL VAR(&N) TYPE(*INT) STG(*DEFINED)",
        "DCL VAR(&N) TYPE(*INT) VAR(&OTHER)",
        "DCL VAR(&N) TYPE(*INT)\nDCL VAR(&n) TYPE(*INT)",
        "DCL VAR(&1N) TYPE(*INT)",
        "DCL VAR(&TOOLONGNAME) TYPE(*INT)",
        "DCL VAR=N TYPE(*INT)",
        "DCL VAR(&N)",
        "SNDPGMMSG MSG('before')\nDCL VAR(&N) TYPE(*INT)",
        "DO\nDCL VAR(&N) TYPE(*INT)\nENDDO",
        "IF COND(1 EQ 1) THEN(DCL VAR(&N) TYPE(*INT))",
    ] {
        assert!(
            Plan::artifact(&format!("PGM\n{body}\nENDPGM")).is_err(),
            "{body}"
        );
    }
}
#[test]
fn known_int_rejects_unknown_operands_narrowing_and_arithmetic_before_any_effect() {
    let declarations = "DCL VAR(&N) TYPE(*INT) LEN(2)\nDCL VAR(&BIG) TYPE(*INT)";
    for statement in [
        "CHGVAR VAR(&N) VALUE(32768)",
        "CHGVAR VAR(&N) VALUE(&BIG)",
        "CHGVAR VAR(&N) VALUE(&MISSING)",
        "CHGVAR VAR(&MISSING) VALUE(1)",
        "CHGVAR VAR(&N) VALUE(1 / 2)",
        "CHGVAR VAR(&N) VALUE('1')",
        "CHGVAR VAR(&N) VALUE(1) EXTRA(1)",
        "CHGVAR VAR(&N) VALUE(1) VALUE(2)",
        "IF COND(1 EQ 1 *OR &MISSING EQ 0) THEN(RETURN)",
        "IF COND(&N) THEN(RETURN)",
    ] {
        let source =
            format!("PGM\n{declarations}\nSNDPGMMSG MSG('never emitted')\n{statement}\nENDPGM");
        assert!(Plan::artifact(&source).is_err(), "{statement}");
    }
}
#[test]
fn known_int_validates_inactive_assignments_and_counts_local_statements() {
    let source = "PGM\nDCL VAR(&N) TYPE(*INT) LEN(2)\nIF COND(1 EQ 2) THEN(CHGVAR VAR(&N) VALUE(32768))\nENDPGM";
    assert!(Plan::compile(source).is_err());
    let declarations = (0..128)
        .map(|i| format!("DCL VAR(&N{i}) TYPE(*INT)\n"))
        .collect::<String>();
    assert!(Plan::compile(&format!("PGM\n{declarations}ENDPGM")).is_ok());
    assert!(Plan::compile(&format!("PGM\n{declarations}RETURN\nENDPGM")).is_err());
    let prefix = "PGM\nDCL VAR(&N) TYPE(*INT)\n";
    assert!(
        Plan::compile(&format!(
            "{prefix}{}ENDPGM",
            "CHGVAR VAR(&N) VALUE(1)\n".repeat(127)
        ))
        .is_ok()
    );
    assert!(
        Plan::compile(&format!(
            "{prefix}{}ENDPGM",
            "CHGVAR VAR(&N) VALUE(1)\n".repeat(128)
        ))
        .is_err()
    );
}
#[test]
fn known_do_group_runs_each_command_in_order_and_roundtrips() {
    let source = "PGM\nDO\nSNDPGMMSG MSG('first')\nDO\nSNDPGMMSG MSG('nested')\nENDDO\nSNDPGMMSG MSG('last')\nENDDO\nENDPGM";
    let mut context = Context::default();
    Plan::decode(&Plan::artifact(source).unwrap())
        .unwrap()
        .execute(&mut context)
        .unwrap();
    assert_eq!(context.messages, ["first", "nested", "last"]);
}
#[test]
fn known_if_do_else_do_selects_only_one_whole_group() {
    for taken in [true, false] {
        let source = format!(
            "PGM\nIF COND(1 EQ {} *AND *NOT (2 EQ 3)) THEN(DO)\nSNDPGMMSG MSG('then1')\nSNDPGMMSG MSG('then2')\nENDDO\nELSE CMD(DO)\nSNDPGMMSG MSG('else1')\nSNDPGMMSG MSG('else2')\nENDDO\nSNDPGMMSG MSG('after')\nENDPGM",
            if taken { 1 } else { 2 }
        );
        let mut context = Context::default();
        Plan::compile(&source)
            .unwrap()
            .execute(&mut context)
            .unwrap();
        assert_eq!(
            context.messages,
            if taken {
                vec!["then1", "then2", "after"]
            } else {
                vec!["else1", "else2", "after"]
            }
        );
    }
}
#[test]
fn known_nested_group_else_binds_at_its_own_level() {
    let source = "PGM\nIF COND(1 EQ 1) THEN(DO)\nIF COND(1 EQ 2) THEN(SNDPGMMSG MSG('wrong inner'))\nELSE CMD(DO)\nSNDPGMMSG MSG('inner else')\nENDDO\nENDDO\nELSE CMD(SNDPGMMSG MSG('wrong outer'))\nIF COND(1 EQ 2) THEN(DO)\nIF COND(1 EQ 1) THEN(SNDPGMMSG MSG('inactive inner'))\nENDDO\nELSE CMD(SNDPGMMSG MSG('outer else'))\nENDPGM";
    let mut context = Context::default();
    Plan::compile(source)
        .unwrap()
        .execute(&mut context)
        .unwrap();
    assert_eq!(context.messages, ["inner else", "outer else"]);
}
#[test]
fn known_return_in_a_group_ends_the_plan_and_preserves_the_callers_context() {
    let source = "PGM\nDO\nSNDPGMMSG MSG('before')\nIF COND(1 EQ 1) THEN(DO)\nDO\nRETURN\nENDDO\nRUNSQL SQL('not reached')\nENDDO\nENDDO\nSNDPGMMSG MSG('not reached')\nENDPGM";
    let mut context = Context {
        job: 42,
        cursor: 2,
        active: true,
        fail_sql: true,
        ..Context::default()
    };
    Plan::compile(source)
        .unwrap()
        .execute(&mut context)
        .unwrap();
    assert_eq!(context.messages, ["before"]);
    assert!(context.sql.is_empty());
    assert_eq!((context.job, context.cursor, context.active), (42, 2, true));
    Plan::compile("PGM\nSNDPGMMSG MSG('caller')\nENDPGM")
        .unwrap()
        .execute(&mut context)
        .unwrap();
    assert_eq!(context.messages, ["before", "caller"]);
}
#[test]
fn known_group_sql_is_never_replayed_and_inactive_groups_have_no_effects() {
    let source = "PGM\nIF COND(1 EQ 2) THEN(DO)\nRUNSQL SQL('not sent')\nENDDO\nELSE CMD(DO)\nSNDPGMMSG MSG('before')\nRUNSQL SQL('one attempt')\nSNDPGMMSG MSG('not reached')\nENDDO\nENDPGM";
    let mut context = Context {
        fail_sql: true,
        ..Context::default()
    };
    assert_eq!(
        Plan::compile(source).unwrap().execute(&mut context),
        Err(("22012", "original SQL failure"))
    );
    assert_eq!(context.sql, ["one attempt"]);
    assert_eq!(context.messages, ["before"]);
}
#[test]
fn known_groups_reject_mismatched_delimiters_and_cross_group_else() {
    for body in [
        "DO",
        "ENDDO",
        "DO\nENDDO EXTRA(1)",
        "DO VAR(&X)\nENDDO",
        "DO\nPGM\nENDDO",
        "IF COND(1 EQ 1) THEN(DO)\nELSE CMD(RETURN)\nENDDO",
        "DO\nIF COND(1 EQ 2) THEN(RETURN)\nENDDO\nELSE CMD(RETURN)",
        "IF COND(1 EQ 2) THEN(DO)\nENDDO\nELSE CMD(DO)",
    ] {
        assert!(
            Plan::compile(&format!("PGM\n{body}\nENDPGM")).is_err(),
            "{body}"
        );
    }
}
#[test]
fn known_groups_validate_inactive_and_unreachable_source_before_any_effect() {
    for body in [
        "IF COND(1 EQ 2) THEN(DO)\nCALL PGM(APP/OTHER)\nENDDO",
        "IF COND(1 EQ 1) THEN(RETURN)\nELSE CMD(DO)\nRUNSQL SQL('')\nENDDO",
        "RETURN\nDO\nIF COND(&X EQ 1) THEN(RETURN)\nENDDO",
        "DO\nMONMSG MSGID(CPF0001)\nENDDO",
    ] {
        assert!(
            Plan::artifact(&format!("PGM\n{body}\nENDPGM")).is_err(),
            "{body}"
        );
    }
}
#[test]
fn known_groups_bound_depth_and_charge_delimiters_even_when_empty_or_unreachable() {
    for (depth, valid) in [(16, true), (17, false)] {
        let source = format!(
            "PGM\n{}SNDPGMMSG MSG('deep')\n{}ENDPGM",
            "DO\n".repeat(depth),
            "ENDDO\n".repeat(depth)
        );
        assert_eq!(Plan::compile(&source).is_ok(), valid);
    }
    assert!(Plan::compile(&format!("PGM\n{}ENDPGM", "DO\nENDDO\n".repeat(64))).is_ok());
    assert!(Plan::compile(&format!("PGM\n{}ENDPGM", "DO\nENDDO\n".repeat(65))).is_err());
    assert!(Plan::compile(&format!("PGM\nRETURN\n{}ENDPGM", "DO\nENDDO\n".repeat(64))).is_err());
}
#[test]
fn known_logic_obeys_not_and_or_precedence_and_relational_literals() {
    for (condition, expected) in [
        ("1 EQ 1 *OR 1 EQ 2 *AND 2 EQ 3", true),
        ("1 EQ 2 *AND 1 EQ 1 *OR 2 EQ 2", true),
        ("1 EQ 2 *OR 1 EQ 1 *AND 2 EQ 3", false),
        ("*NOT 1 EQ 2 *AND 3 GE 2", true),
        ("*NOT 1 EQ 1 *OR 3 LT 2", false),
        ("*NOT *NOT -2 LE +1", true),
    ] {
        let mut context = Context::default();
        Plan::compile(&format!("PGM\nIF COND({condition}) THEN(SNDPGMMSG MSG('yes'))\nELSE CMD(SNDPGMMSG MSG('no'))\nENDPGM")).unwrap().execute(&mut context).unwrap();
        assert_eq!(
            context.messages,
            [if expected { "yes" } else { "no" }],
            "{condition}"
        );
    }
}
#[test]
fn known_logic_parentheses_override_precedence_and_allow_negated_groups() {
    for (condition, expected) in [
        ("(1 EQ 1 *OR 1 EQ 2) *AND 2 EQ 3", false),
        ("*NOT (1 EQ 2 *OR 2 EQ 3)", true),
        ("((1 EQ 1)) *AND (*NOT (2 EQ 3))", true),
        ("(1 EQ 1 *OR (2 EQ 3 *AND 4 EQ 5))", true),
    ] {
        let mut context = Context::default();
        Plan::compile(&format!(
            "PGM\nIF COND({condition}) THEN(SNDPGMMSG MSG('yes'))\nENDPGM"
        ))
        .unwrap()
        .execute(&mut context)
        .unwrap();
        assert_eq!(!context.messages.is_empty(), expected, "{condition}");
    }
}
#[test]
fn known_logic_does_not_hide_invalid_operands_behind_boolean_selection() {
    for condition in [
        "1 EQ 1 *OR &MISSING EQ 2",
        "1 EQ 2 *AND 1.0 EQ 1",
        "1 EQ 1 *OR 9223372036854775808 EQ 0",
        "1 EQ 2 *AND (1 BAD 2)",
        "1 EQ 1 *OR (1 EQ 1 *OR &X EQ 1)",
        "1 EQ 1 *OR",
        "*NOT",
        "1 EQ 1 2 EQ 2",
        "1 EQ 1 *XOR 2 EQ 2",
    ] {
        assert!(
            Plan::artifact(&format!("PGM\nIF COND({condition}) THEN(RETURN)\nENDPGM")).is_err(),
            "{condition}"
        );
    }
}
#[test]
fn known_logic_has_bounded_group_unary_depth_and_total_condition_work() {
    for (condition, valid) in [
        (format!("{}1 EQ 1{}", "(".repeat(32), ")".repeat(32)), true),
        (format!("{}1 EQ 1{}", "(".repeat(33), ")".repeat(33)), false),
        (format!("{}1 EQ 1", "*NOT ".repeat(32)), true),
        (format!("{}1 EQ 1", "*NOT ".repeat(33)), false),
        (
            std::iter::repeat_n("1 EQ 1", 64)
                .collect::<Vec<_>>()
                .join(" *OR "),
            true,
        ),
        (
            std::iter::repeat_n("1 EQ 1", 65)
                .collect::<Vec<_>>()
                .join(" *OR "),
            false,
        ),
    ] {
        assert_eq!(
            Plan::compile(&format!("PGM\nIF COND({condition}) THEN(RETURN)\nENDPGM")).is_ok(),
            valid,
            "{condition}"
        );
    }
}
#[test]
fn known_logic_keeps_sql_errors_and_one_borrowed_context() {
    let mut context = Context {
        job: 42,
        cursor: 2,
        active: true,
        fail_sql: true,
        ..Context::default()
    };
    let plan = Plan::compile("PGM\nIF COND(1 EQ 2 *OR *NOT (2 EQ 2)) THEN(RUNSQL SQL('not sent'))\nELSE CMD(SNDPGMMSG MSG('selected'))\nIF COND(1 EQ 1 *AND (2 GE 1)) THEN(RUNSQL SQL('one attempt'))\nENDPGM").unwrap();
    assert_eq!(
        plan.execute(&mut context),
        Err(("22012", "original SQL failure"))
    );
    assert_eq!(context.sql, ["one attempt"]);
    assert_eq!(context.messages, ["selected"]);
    assert_eq!((context.job, context.cursor, context.active), (42, 2, true));
}
#[test]
fn known_logic_rejects_bare_and_dynamic_values_without_general_logical_typing() {
    for condition in [
        "1",
        "0",
        "*TRUE",
        "&FLAG",
        "*NOT &FLAG",
        "'1'",
        "1 EQ 1 *AND &FLAG",
    ] {
        assert!(
            Plan::compile(&format!("PGM\nIF COND({condition}) THEN(RETURN)\nENDPGM")).is_err(),
            "{condition}"
        );
    }
}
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
