//! Cross-interaction regressions with independent traces and failure positions.
use super::{Host, Plan};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Event {
    Message(String),
    Sql(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Failure {
    Resource,
    UncertainTransport,
}

struct AuditHost {
    attempted: Vec<Event>,
    effects: Vec<Event>,
    fail: Option<(usize, Failure)>,
    job: (u64, u64, bool),
}

impl Default for AuditHost {
    fn default() -> Self {
        Self {
            attempted: Vec::new(),
            effects: Vec::new(),
            fail: None,
            job: (42, 2, true),
        }
    }
}

impl AuditHost {
    fn record(&mut self, event: Event) -> Result<(), Failure> {
        self.attempted.push(event.clone());
        if let Some((at, failure)) = self.fail
            && at == self.attempted.len()
        {
            // Model both rejection before an effect and an uncertain result
            // after an effect. Neither permits implicit replay by the plan.
            if failure == Failure::UncertainTransport {
                self.effects.push(event);
            }
            return Err(failure);
        }
        self.effects.push(event);
        Ok(())
    }
}

impl Host for AuditHost {
    type Error = Failure;
    fn run_sql(&mut self, sql: &str) -> Result<(), Self::Error> {
        self.record(Event::Sql(sql.into()))
    }
    fn send_message(&mut self, text: &str) -> Result<(), Self::Error> {
        self.record(Event::Message(text.into()))
    }
}

fn message(text: &str) -> Event {
    Event::Message(text.into())
}
fn sql(text: &str) -> Event {
    Event::Sql(text.into())
}

#[test]
fn control_matrix_matches_a_direct_loop_with_early_return() {
    for start in [-1, 0] {
        for limit in 0..=5 {
            for step in [1, 2] {
                for stop in 0..=6 {
                    let source = format!(
                        "PGM\nDCL VAR(&I) TYPE(*INT) LEN(2) VALUE({start})\nDOWHILE COND(*NOT (&I GE {limit}))\nIF COND(&I LT 2) THEN(SNDPGMMSG MSG('low'))\nELSE CMD(SNDPGMMSG MSG('high'))\nIF COND(&I EQ {stop}) THEN(RETURN)\nCHGVAR VAR(&I) VALUE(&I + {step})\nENDDO\nSNDPGMMSG MSG('done')\nENDPGM"
                    );
                    let mut expected = Vec::new();
                    let mut value = start;
                    let mut returned = false;
                    while value < limit {
                        expected.push(message(if value < 2 { "low" } else { "high" }));
                        if value == stop {
                            returned = true;
                            break;
                        }
                        value += step;
                    }
                    if !returned {
                        expected.push(message("done"));
                    }
                    let plan = Plan::decode(&Plan::artifact(&source).unwrap()).unwrap();
                    let mut host = AuditHost::default();
                    plan.execute(&mut host).unwrap();
                    assert_eq!(
                        host.effects, expected,
                        "start={start} limit={limit} step={step} stop={stop}"
                    );
                    assert_eq!(host.job, (42, 2, true));
                }
            }
        }
    }
}

#[test]
fn assignment_matrix_reads_all_operands_before_replacing_the_target() {
    for left in -3..=3 {
        for right in -3..=3 {
            let expected = left + 3 * right;
            let source = format!(
                "PGM\nDCL VAR(&A) TYPE(*INT) LEN(2) VALUE({left})\nDCL VAR(&B) TYPE(*INT) LEN(2) VALUE({right})\nCHGVAR VAR(&A) VALUE((&A + &B) * 2 - (&A - &B))\nIF COND(&A EQ {expected}) THEN(SNDPGMMSG MSG('equal'))\nELSE CMD(SNDPGMMSG MSG('wrong'))\nENDPGM"
            );
            let mut host = AuditHost::default();
            Plan::compile(&source).unwrap().execute(&mut host).unwrap();
            assert_eq!(host.effects, [message("equal")], "{left}, {right}");
        }
    }
}

#[test]
fn every_host_failure_position_stops_without_replay_or_job_cleanup() {
    let source = "PGM\nDCL VAR(&I) TYPE(*INT)\nDOWHILE COND(&I LT 3)\nSNDPGMMSG MSG('iteration')\nRUNSQL SQL('step')\nCHGVAR VAR(&I) VALUE(&I + 1)\nENDDO\nSNDPGMMSG MSG('done')\nENDPGM";
    let plan = Plan::compile(source).unwrap();
    let expected = [
        message("iteration"),
        sql("step"),
        message("iteration"),
        sql("step"),
        message("iteration"),
        sql("step"),
        message("done"),
    ];
    for at in 1..=expected.len() {
        for failure in [Failure::Resource, Failure::UncertainTransport] {
            let mut host = AuditHost {
                fail: Some((at, failure)),
                ..AuditHost::default()
            };
            assert_eq!(plan.execute(&mut host), Err(failure));
            assert_eq!(host.attempted, expected[..at]);
            let effects = if failure == Failure::Resource {
                at - 1
            } else {
                at
            };
            assert_eq!(host.effects, expected[..effects]);
            assert_eq!(host.job, (42, 2, true));
        }
    }
    let mut fresh = AuditHost::default();
    plan.execute(&mut fresh).unwrap();
    assert_eq!(fresh.effects, expected);
}

#[test]
fn nested_loop_return_leaves_both_loops_but_the_caller_can_continue() {
    let source = "PGM\nDCL VAR(&I) TYPE(*INT)\nDCL VAR(&J) TYPE(*INT)\nDOWHILE COND(&I LT 2)\nCHGVAR VAR(&J) VALUE(0)\nDOWHILE COND(&J LT 2)\nIF COND(&J EQ 1) THEN(RETURN)\nSNDPGMMSG MSG('before')\nCHGVAR VAR(&J) VALUE(&J + 1)\nENDDO\nCHGVAR VAR(&I) VALUE(&I + 1)\nENDDO\nRUNSQL SQL('not reached')\nENDPGM";
    let mut host = AuditHost::default();
    Plan::compile(source).unwrap().execute(&mut host).unwrap();
    Plan::compile("PGM\nRUNSQL SQL('caller')\nENDPGM")
        .unwrap()
        .execute(&mut host)
        .unwrap();
    assert_eq!(host.effects, [message("before"), sql("caller")]);
    assert_eq!(host.job, (42, 2, true));
}

#[test]
fn inactive_loop_return_does_not_escape_the_selected_else_or_mutate_locals() {
    let source = "PGM\nDCL VAR(&I) TYPE(*INT) VALUE(1)\nIF COND(1 EQ 2) THEN(DOWHILE COND(1 EQ 1))\nCHGVAR VAR(&I) VALUE(99)\nRETURN\nENDDO\nELSE CMD(DO)\nSNDPGMMSG MSG('selected')\nENDDO\nIF COND(&I EQ 1) THEN(RUNSQL SQL('unchanged'))\nENDPGM";
    let mut host = AuditHost::default();
    Plan::compile(source).unwrap().execute(&mut host).unwrap();
    assert_eq!(host.effects, [message("selected"), sql("unchanged")]);
}

#[test]
fn invalid_commands_cannot_hide_in_any_closed_control_context() {
    let wrappers = [
        ("SNDPGMMSG MSG('before')\n", ""),
        ("IF COND(1 EQ 2) THEN(DO)\n", "ENDDO\n"),
        ("DOWHILE COND(1 EQ 2)\n", "ENDDO\n"),
        ("RETURN\nDO\n", "ENDDO\n"),
        ("IF COND(1 EQ 1) THEN(RETURN)\nELSE CMD(DO)\n", "ENDDO\n"),
    ];
    for command in [
        "CALL PGM(APP/OTHER)",
        "MONMSG MSGID(CPF0001)",
        "CHGVAR VAR(&I) VALUE(32768)",
        "CHGVAR VAR(&I) VALUE(1 / 0)",
        "IF COND(&UNKNOWN EQ 1) THEN(RETURN)",
        "ELSE CMD(RETURN)",
    ] {
        for (prefix, suffix) in wrappers {
            let source =
                format!("PGM\nDCL VAR(&I) TYPE(*INT) LEN(2)\n{prefix}{command}\n{suffix}ENDPGM");
            assert!(Plan::artifact(&source).is_err(), "{source}");
        }
    }
}

#[test]
fn quoted_control_text_and_utf8_comments_stay_data_through_artifact_and_loop() {
    let text = "DOWHILE COND(1 EQ 1) /* é */ it's &I + 1";
    let source = format!(
        "PGM\n/* á\ncomment */ DCL VAR(&I) TYPE(*INT)\nDOWHILE COND(&I LT 2)\nSNDPGMMSG MSG({})\nRUNSQL SQL('/* literal */ IF (&I)')\nCHGVAR VAR(&I) VALUE(&I + 1)\nENDDO\nENDPGM",
        crate::cl::quote_value(text)
    );
    let mut host = AuditHost::default();
    Plan::decode(&Plan::artifact(&source).unwrap())
        .unwrap()
        .execute(&mut host)
        .unwrap();
    assert_eq!(
        host.effects,
        [
            message(text),
            sql("/* literal */ IF (&I)"),
            message(text),
            sql("/* literal */ IF (&I)")
        ]
    );
}

#[test]
fn inactive_branches_keep_byte_limits_and_zero_iteration_loops_emit_nothing() {
    for (command, maximum) in [("SNDPGMMSG MSG", 4096), ("RUNSQL SQL", 5000)] {
        for (bytes, valid) in [(maximum, true), (maximum + 1, false)] {
            let literal = if bytes % 2 == 0 {
                "é".repeat(bytes / 2)
            } else {
                format!("{}x", "é".repeat(bytes / 2))
            };
            let source = format!(
                "PGM\nDOWHILE COND(1 EQ 2)\n{command}('{}')\nENDDO\nENDPGM",
                literal
            );
            let plan = Plan::compile(&source);
            assert_eq!(plan.is_ok(), valid);
            if let Ok(plan) = plan {
                let mut host = AuditHost::default();
                plan.execute(&mut host).unwrap();
                assert!(host.attempted.is_empty());
            }
        }
    }
}
