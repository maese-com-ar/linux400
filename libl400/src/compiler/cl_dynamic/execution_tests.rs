use super::*;
use crate::compiler::cl_plan::Host;
use std::sync::Arc;
#[derive(Debug, PartialEq, Eq)]
struct Marker;
struct JobPort {
    scope: Scope,
    left: usize,
    events: Vec<String>,
    error: Arc<Marker>,
    fail_sql: bool,
    authorized: bool,
    switch: bool,
    revoke_message: bool,
    switch_message: bool,
    checks: usize,
    reject_mutation: bool,
    mutations: usize,
    job: (u64, u64, bool),
}
impl JobPort {
    fn new(scope: Scope, left: usize) -> Self {
        Self {
            scope,
            left,
            events: Vec::new(),
            error: Arc::new(Marker),
            fail_sql: false,
            authorized: true,
            switch: false,
            revoke_message: false,
            switch_message: false,
            checks: 0,
            reject_mutation: false,
            mutations: 0,
            job: (42, 2, true),
        }
    }
}
impl Host for JobPort {
    type Error = Arc<Marker>;
    fn run_sql(&mut self, s: &str) -> Result<(), Self::Error> {
        self.events.push(format!("SQL:{s}"));
        if self.fail_sql {
            Err(self.error.clone())
        } else {
            Ok(())
        }
    }
    fn send_message(&mut self, s: &str) -> Result<(), Self::Error> {
        self.events.push(format!("MSG:{s}"));
        if self.revoke_message {
            self.authorized = false;
        }
        if self.switch_message {
            self.scope = Scope::new();
        }
        Ok(())
    }
}
impl DynamicHost for JobPort {
    fn scope(&self) -> &Scope {
        &self.scope
    }
    fn checkpoint(&mut self, kind: Step) -> Result<(), Self::Error> {
        self.checks += 1;
        if !self.authorized {
            return Err(self.error.clone());
        }
        if !matches!(kind, Step::Enter | Step::Exit) {
            if self.left == 0 {
                return Err(self.error.clone());
            }
            self.left -= 1;
        }
        if self.switch {
            self.scope = Scope::new();
            self.switch = false;
        }
        Ok(())
    }
    fn mutation_boundary(&mut self) -> Result<resource::Boundary, Self::Error> {
        self.mutations += 1;
        if self.reject_mutation {
            Err(self.error.clone())
        } else {
            Ok(resource::Boundary::untracked())
        }
    }
}
/// Compiler/frame semantics only; this host is not an authenticated Context.
#[test]
fn rejection_between_expression_and_alias_write_preserves_the_caller_cell() {
    let program = Template::parse(
        "PGM PARM(&N)\nDCL VAR(&N) TYPE(*INT)\nCHGVAR VAR(&N) VALUE(&N + 1)\nENDPGM",
    )
    .unwrap();
    let owner = Scope::new();
    let mut cells = CallerFrame::new(owner.clone());
    cells.define("&X", Width::Int4, 7).unwrap();
    let mut host = JobPort::new(owner, 1000);
    host.reject_mutation = true;
    let result = program.execute(&mut host, &mut cells, &arguments("&X").unwrap());
    assert!(
        matches!(result, Err(ExecuteError::Host(ref error)) if Arc::ptr_eq(error, &host.error))
    );
    assert_eq!(host.mutations, 1);
    assert_eq!(cells.value("&X").unwrap(), 7);
    assert!(host.events.is_empty());
}
#[test]
fn dynamic_inputs_drive_a_sequential_loop_and_write_back_by_reference() {
    let program=Template::parse("PGM PARM(&N)\nDCL VAR(&N) TYPE(*INT)\nDOWHILE COND(&N GT 0)\nSNDPGMMSG MSG('iteration')\nCHGVAR VAR(&N) VALUE(&N - 1)\nENDDO\nENDPGM").unwrap();
    for count in [0, 3] {
        let owner = Scope::new();
        let mut cells = CallerFrame::new(owner.clone());
        cells.define("&X", Width::Int4, count).unwrap();
        let mut host = JobPort::new(owner, 10000);
        program
            .execute(&mut host, &mut cells, &arguments("&X").unwrap())
            .unwrap();
        assert_eq!(host.events, vec!["MSG:iteration"; count as usize]);
        assert_eq!(cells.value("&X").unwrap(), 0);
        assert_eq!(host.job, (42, 2, true));
    }
}
#[test]
fn aliases_are_live_and_effects_before_a_host_error_are_not_rolled_back() {
    let program=Template::parse("PGM PARM(&A &B)\nDCL VAR(&A) TYPE(*INT)\nDCL VAR(&B) TYPE(*INT)\nCHGVAR VAR(&A) VALUE(1)\nSNDPGMMSG MSG('before')\nCHGVAR VAR(&B) VALUE(&A + 1)\nRUNSQL SQL('once')\nCHGVAR VAR(&A) VALUE(99)\nENDPGM").unwrap();
    let owner = Scope::new();
    let mut cells = CallerFrame::new(owner.clone());
    cells.define("&X", Width::Int4, 7).unwrap();
    let mut host = JobPort::new(owner, 1000);
    host.fail_sql = true;
    let result = program.execute(&mut host, &mut cells, &arguments("&X &X").unwrap());
    match result {
        Err(ExecuteError::Host(error)) => assert!(Arc::ptr_eq(&error, &host.error)),
        _ => panic!("original Host error required"),
    }
    assert_eq!(host.events, ["MSG:before", "SQL:once"]);
    assert_eq!(cells.value("&X").unwrap(), 2);
    assert_eq!(host.job, (42, 2, true));
}
#[test]
fn value_dependent_overflow_happens_after_prior_messages_and_preserves_prior_state() {
    let program=Template::parse("PGM PARM(&N)\nDCL VAR(&N) TYPE(*INT)\nSNDPGMMSG MSG('before')\nCHGVAR VAR(&N) VALUE(&N + 1)\nSNDPGMMSG MSG('after')\nENDPGM").unwrap();
    let owner = Scope::new();
    let mut cells = CallerFrame::new(owner.clone());
    cells
        .define("&X", Width::Int4, i64::from(i32::MAX))
        .unwrap();
    let mut host = JobPort::new(owner, 1000);
    assert_eq!(
        program.execute(&mut host, &mut cells, &arguments("&X").unwrap()),
        Err(ExecuteError::Local(Fault::Overflow))
    );
    assert_eq!(host.events, ["MSG:before"]);
    assert_eq!(cells.value("&X").unwrap(), i64::from(i32::MAX));
}
#[test]
fn return_unwinds_nested_control_and_keeps_the_callers_context() {
    let program=Template::parse("PGM PARM(&N)\nDCL VAR(&N) TYPE(*INT)\nDO\nDOWHILE COND(&N GT 0)\nCHGVAR VAR(&N) VALUE(&N - 1)\nIF COND(&N EQ 1) THEN(RETURN)\nELSE CMD(SNDPGMMSG MSG('continues'))\nENDDO\nENDDO\nRUNSQL SQL('not reached')\nENDPGM").unwrap();
    let owner = Scope::new();
    let mut cells = CallerFrame::new(owner.clone());
    cells.define("&X", Width::Int4, 3).unwrap();
    let mut host = JobPort::new(owner, 1000);
    program
        .execute(&mut host, &mut cells, &arguments("&X").unwrap())
        .unwrap();
    assert_eq!(cells.value("&X").unwrap(), 1);
    assert_eq!(host.events, ["MSG:continues"]);
    assert_eq!(host.job, (42, 2, true));
}
#[test]
fn the_same_job_budget_is_not_reset_between_invocations_or_skipped_in_pure_loops() {
    let program = Template::parse("PGM\nSNDPGMMSG MSG('one')\nENDPGM").unwrap();
    let owner = Scope::new();
    let mut cells = CallerFrame::new(owner.clone());
    let mut host = JobPort::new(owner, 1);
    program.execute(&mut host, &mut cells, &[]).unwrap();
    assert!(matches!(
        program.execute(&mut host, &mut cells, &[]),
        Err(ExecuteError::Host(_))
    ));
    assert_eq!(host.events, ["MSG:one"]);
    assert_eq!(host.left, 0);
    let looped = Template::parse("PGM\nDOWHILE COND(1 EQ 1)\nENDDO\nENDPGM").unwrap();
    assert!(matches!(
        looped.execute(&mut host, &mut cells, &[]),
        Err(ExecuteError::Host(_))
    ));
    assert_eq!(host.events, ["MSG:one"]);
}
#[test]
fn a_hard_ceiling_stops_a_loop_even_if_the_job_port_has_an_excessive_budget() {
    let program = Template::parse("PGM\nDOWHILE COND(1 EQ 1)\nENDDO\nENDPGM").unwrap();
    let owner = Scope::new();
    let mut cells = CallerFrame::new(owner.clone());
    let mut host = JobPort::new(owner, 100000);
    assert_eq!(
        program.execute(&mut host, &mut cells, &[]),
        Err(ExecuteError::Local(Fault::Capacity))
    );
    assert!(host.events.is_empty());
}
#[test]
fn scope_switch_or_authority_rejection_stops_before_any_action() {
    let program = Template::parse("PGM\nSNDPGMMSG MSG('never')\nENDPGM").unwrap();
    for switch in [true, false] {
        let owner = Scope::new();
        let mut cells = CallerFrame::new(owner.clone());
        let mut host = JobPort::new(owner, 100);
        host.switch = switch;
        host.authorized = switch;
        let result = program.execute(&mut host, &mut cells, &[]);
        assert!(result.is_err());
        assert!(host.events.is_empty());
    }
}
#[test]
fn unsupported_or_unknown_source_is_rejected_in_unselected_branches() {
    for statement in [
        "CALL PGM(APP/X)",
        "MONMSG MSGID(CPF0001)",
        "CHGVAR VAR(&UNKNOWN) VALUE(1)",
        "DCL VAR(&L) TYPE(*CHAR)",
        "CHGVAR VAR(&N) VALUE(1 / 2)",
    ] {
        let source = format!(
            "PGM PARM(&N)\nDCL VAR(&N) TYPE(*INT)\nIF COND(1 EQ 2) THEN(DO)\n{statement}\nENDDO\nENDPGM"
        );
        assert!(Template::parse(&source).is_err(), "{statement}");
    }
    for source in [
        "PGM PARM(&N)\nENDPGM",
        "PGM PARM(&N)\nDCL VAR(&N) TYPE(*INT) VALUE(0)\nENDPGM",
        "PGM\nDCL VAR(&N) TYPE(*INT) LEN(8)\nENDPGM",
    ] {
        assert!(Template::parse(source).is_err());
    }
}
#[test]
fn argument_binding_rejects_decimal_character_and_unknown_references_before_checkpoint() {
    let program =
        Template::parse("PGM PARM(&N)\nDCL VAR(&N) TYPE(*INT)\nSNDPGMMSG MSG('never')\nENDPGM")
            .unwrap();
    for input in ["3", "'3'", "&MISSING", "(3 (*INT 2))", ""] {
        let owner = Scope::new();
        let mut cells = CallerFrame::new(owner.clone());
        let mut host = JobPort::new(owner, 100);
        assert!(
            program
                .execute(&mut host, &mut cells, &arguments(input).unwrap())
                .is_err()
        );
        assert_eq!(host.checks, 0);
        assert!(host.events.is_empty());
    }
}

#[test]
fn different_calls_use_fresh_literal_temporaries_and_the_same_job_budget() {
    let program=Template::parse("PGM PARM(&N)\nDCL VAR(&N) TYPE(*INT)\nCHGVAR VAR(&N) VALUE(&N + 1)\nIF COND(*NOT (&N NE 2) *AND 1 EQ 1) THEN(SNDPGMMSG MSG('two'))\nELSE CMD(SNDPGMMSG MSG('other'))\nENDPGM").unwrap();
    let owner = Scope::new();
    let mut cells = CallerFrame::new(owner.clone());
    cells.define("&X", Width::Int4, 99).unwrap();
    let mut host = JobPort::new(owner, 1000);
    program
        .execute(&mut host, &mut cells, &arguments("(1 (*INT 4))").unwrap())
        .unwrap();
    let left = host.left;
    program
        .execute(&mut host, &mut cells, &arguments("(2 (*INT 4))").unwrap())
        .unwrap();
    assert!(host.left < left);
    assert_eq!(host.events, ["MSG:two", "MSG:other"]);
    assert_eq!(cells.value("&X").unwrap(), 99);
}
#[test]
fn an_unselected_value_dependent_fault_is_not_executed() {
    let program=Template::parse("PGM PARM(&N)\nDCL VAR(&N) TYPE(*INT)\nIF COND(&N LT 0) THEN(CHGVAR VAR(&N) VALUE(&N + 1))\nELSE CMD(SNDPGMMSG MSG('safe'))\nENDPGM").unwrap();
    let owner = Scope::new();
    let mut cells = CallerFrame::new(owner.clone());
    cells
        .define("&X", Width::Int4, i64::from(i32::MAX))
        .unwrap();
    let mut host = JobPort::new(owner, 1000);
    program
        .execute(&mut host, &mut cells, &arguments("&X").unwrap())
        .unwrap();
    assert_eq!(host.events, ["MSG:safe"]);
    assert_eq!(cells.value("&X").unwrap(), i64::from(i32::MAX));
}
#[test]
fn quota_during_expression_never_partially_replaces_the_destination() {
    let program=Template::parse("PGM PARM(&N)\nDCL VAR(&N) TYPE(*INT)\nSNDPGMMSG MSG('before')\nCHGVAR VAR(&N) VALUE((&N + 1) * (&N + 2))\nRUNSQL SQL('once')\nSNDPGMMSG MSG('after')\nENDPGM").unwrap();
    let expected = ["MSG:before", "SQL:once", "MSG:after"];
    for budget in 0..30 {
        let owner = Scope::new();
        let mut cells = CallerFrame::new(owner.clone());
        cells.define("&X", Width::Int4, 7).unwrap();
        let mut host = JobPort::new(owner, budget);
        let result = program.execute(&mut host, &mut cells, &arguments("&X").unwrap());
        if let Err(ExecuteError::Host(error)) = result {
            assert!(Arc::ptr_eq(&error, &host.error));
        } else {
            assert!(result.is_ok());
        }
        assert!(matches!(cells.value("&X").unwrap(), 7 | 72));
        assert_eq!(host.events, expected[..host.events.len()]);
    }
}
#[test]
fn exit_checks_can_reject_after_effect_without_rollback_or_replay() {
    let program=Template::parse("PGM PARM(&N)\nDCL VAR(&N) TYPE(*INT)\nCHGVAR VAR(&N) VALUE(2)\nSNDPGMMSG MSG('effect')\nENDPGM").unwrap();
    let owner = Scope::new();
    let mut cells = CallerFrame::new(owner.clone());
    cells.define("&X", Width::Int4, 7).unwrap();
    let mut host = JobPort::new(owner, 1000);
    host.revoke_message = true;
    assert!(matches!(
        program.execute(&mut host, &mut cells, &arguments("&X").unwrap()),
        Err(ExecuteError::Host(_))
    ));
    assert_eq!(cells.value("&X").unwrap(), 2);
    assert_eq!(host.events, ["MSG:effect"]);
}
#[test]
fn scope_change_after_a_message_prevents_later_parameter_writes() {
    let program=Template::parse("PGM PARM(&N)\nDCL VAR(&N) TYPE(*INT)\nSNDPGMMSG MSG('effect')\nCHGVAR VAR(&N) VALUE(99)\nENDPGM").unwrap();
    let owner = Scope::new();
    let mut cells = CallerFrame::new(owner.clone());
    cells.define("&X", Width::Int4, 7).unwrap();
    let mut host = JobPort::new(owner, 1000);
    host.switch_message = true;
    assert_eq!(
        program.execute(&mut host, &mut cells, &arguments("&X").unwrap()),
        Err(ExecuteError::Local(Fault::ForeignScope))
    );
    assert_eq!(cells.value("&X").unwrap(), 7);
    assert_eq!(host.events, ["MSG:effect"]);
}
#[test]
fn source_depth_and_expression_work_boundaries_are_preserved() {
    for (depth, valid) in [(16, true), (17, false)] {
        assert_eq!(
            Template::parse(&format!(
                "PGM\n{}RETURN\n{}ENDPGM",
                "DO\n".repeat(depth),
                "ENDDO\n".repeat(depth)
            ))
            .is_ok(),
            valid
        );
    }
    for (count, valid) in [(128, true), (129, false)] {
        let value = std::iter::repeat_n("1", count)
            .collect::<Vec<_>>()
            .join(" + ");
        assert_eq!(
            Template::parse(&format!(
                "PGM\nDCL VAR(&N) TYPE(*INT)\nCHGVAR VAR(&N) VALUE({value})\nENDPGM"
            ))
            .is_ok(),
            valid
        );
    }
    assert!(Template::parse(&format!("PGM\n{}ENDPGM", "RETURN\n".repeat(128))).is_ok());
    assert!(Template::parse(&format!("PGM\n{}ENDPGM", "RETURN\n".repeat(129))).is_err());
    assert!(Template::parse(&" ".repeat(65537)).is_err());
}
#[test]
fn unsupported_types_narrowing_and_cond_arithmetic_remain_gated() {
    for body in [
        "DCL VAR(&N) TYPE(*INT) LEN(2)\nDCL VAR(&W) TYPE(*INT)\nCHGVAR VAR(&N) VALUE(&W)",
        "DCL VAR(&N) TYPE(*INT)\nIF COND(&N + 1 EQ 2) THEN(RETURN)",
        "DCL VAR(&N) TYPE(*LGL)",
        "DCL VAR(&N) TYPE(*CHAR)",
        "DCL VAR(&N) TYPE(*DEC)",
    ] {
        assert!(
            Template::parse(&format!("PGM\n{body}\nENDPGM")).is_err(),
            "{body}"
        );
    }
    assert!(
        crate::compiler::cl_plan::Plan::compile("PGM PARM(&N)\nDCL VAR(&N) TYPE(*INT)\nENDPGM")
            .is_err()
    );
}
#[test]
fn forged_typed_values_and_wrong_scope_are_rechecked_before_host_checkpoints() {
    let program =
        Template::parse("PGM PARM(&N)\nDCL VAR(&N) TYPE(*INT)\nSNDPGMMSG MSG('never')\nENDPGM")
            .unwrap();
    let owner = Scope::new();
    let mut cells = CallerFrame::new(owner.clone());
    let mut host = JobPort::new(owner, 1000);
    assert_eq!(
        program.execute(
            &mut host,
            &mut cells,
            &[Argument::Integer(i64::MAX, Width::Int4)]
        ),
        Err(ExecuteError::Local(Fault::Overflow))
    );
    assert_eq!(host.checks, 0);
    let mut foreign = CallerFrame::new(Scope::new());
    assert_eq!(
        program.execute(&mut host, &mut foreign, &arguments("(1 (*INT 4))").unwrap()),
        Err(ExecuteError::Local(Fault::ForeignScope))
    );
    assert_eq!(host.checks, 0);
}
