//! Actual generated/compiled code and real in-process record operations.
//! SQL replies are synthetic, with no installed runtime or database engine.
use l400_format_bindings::{Kind, RecordBinding};
use l400_prtf::Values;
use l400_rpg_frontend::{
    ExecutionLimits,
    io::{InputFile, InputSession, IoProgram},
    sql::{InstructionKind, SqlProgram, TransactionControl},
};
use l400_rpg_native_example as compiled;
use std::collections::BTreeMap;

const SOURCE: &str = include_str!("../../examples/local_record_buffers.rpgle");
const SQL: &str = include_str!("../../examples/local_record_sql.rpgle");
fn layout() -> RecordBinding {
    RecordBinding::compile(
        Kind::Printer,
        include_str!("../../examples/record_input.dds"),
        "LINE",
    )
    .unwrap()
}
fn row(dept: &str, id: &str, amount: &str) -> Vec<u8> {
    layout()
        .encode(&Values::from([
            ("DEPT".into(), dept.into()),
            ("ID".into(), id.into()),
            ("AMOUNT".into(), amount.into()),
        ]))
        .unwrap()
}
fn data() -> Vec<Vec<u8>> {
    vec![
        row("A", "2", "1.25"),
        row("B", "1", "10.00"),
        row("A", "1", "2.50"),
        row("A", "2", "3.75"),
    ]
}
fn session(p: &IoProgram) -> InputSession {
    let b = p
        .bind_file_scoped("Orders", Some("Edit"), "Row", &layout(), &["DEPT", "ID"])
        .unwrap();
    p.bind_inputs(vec![InputFile::from_records(&b, &data()).unwrap()])
        .unwrap()
}

#[test]
fn compiled_local_buffers_mutate_scan_and_recurse_without_shared_row_storage() {
    let p = IoProgram::compile(SOURCE).unwrap();
    let native = compiled::local_record_buffers::program(&p).unwrap();
    let mut interpreted = session(&p);
    let mut compiled = session(&p);
    let mut a = p.host_frame(&BTreeMap::new()).unwrap();
    let mut b = native.host_frame(&BTreeMap::new()).unwrap();
    interpreted.execute(&mut a).unwrap();
    compiled.execute_native(&native, &mut b).unwrap();
    for (name, value) in [
        ("Total", "21.25"),
        ("Rows", "4"),
        ("Fresh", "0.00"),
        ("Grouped", "5.00"),
        ("GroupRows", "2"),
    ] {
        assert_eq!(a.text(name).unwrap(), value);
        assert_eq!(b.text(name).unwrap(), value);
    }
    assert_eq!(
        interpreted.records("Orders").unwrap(),
        compiled.records("Orders").unwrap()
    );
    assert_eq!(
        interpreted.file_status("Orders").unwrap(),
        compiled.file_status("Orders").unwrap()
    );
    assert!(a.text("Row.AMOUNT").is_err() && b.text("Row.AMOUNT").is_err());
}

#[test]
fn bounded_native_failures_preserve_the_same_record_and_global_effect_prefix() {
    let p = IoProgram::compile(SOURCE).unwrap();
    let native = compiled::local_record_buffers::program(&p).unwrap();
    let mut failures = 0;
    for steps in [1, 2, 4, 8, 16, 32, 64, 128] {
        for call_depth in [1, 2, 3, 8] {
            let limits = ExecutionLimits { steps, call_depth };
            let mut a = session(&p);
            let mut b = session(&p);
            let mut fa = p.host_frame(&BTreeMap::new()).unwrap();
            let mut fb = native.host_frame(&BTreeMap::new()).unwrap();
            let left = a.execute_with_limits(&mut fa, limits);
            let right = b.execute_native_with_limits(&native, &mut fb, limits);
            assert_eq!(left, right, "{steps}/{call_depth}");
            failures += usize::from(left.is_err());
            for name in p.variables() {
                assert_eq!(
                    fa.text(&name).unwrap(),
                    fb.text(&name).unwrap(),
                    "{name}/{steps}/{call_depth}"
                );
            }
            assert_eq!(a.records("Orders").unwrap(), b.records("Orders").unwrap());
            assert_eq!(
                a.file_status("Orders").unwrap(),
                b.file_status("Orders").unwrap()
            );
        }
    }
    assert!(failures > 0);
}

#[test]
fn local_record_and_sql_buffers_share_live_cells_but_not_rollback_atomicity() {
    let p = SqlProgram::precompile_with_records(SQL).unwrap();
    let native = compiled::local_record_sql::program(&p).unwrap();
    for native_mode in [false, true] {
        let b = p
            .bind_file_scoped("Orders", Some("Adjust"), "Row", &layout(), &["DEPT", "ID"])
            .unwrap();
        let mut records = p
            .bind_records(vec![
                InputFile::from_records(&b, &[row("A", "1", "2.50")]).unwrap(),
            ])
            .unwrap();
        let mut f = p.host_frame(&BTreeMap::new()).unwrap();
        let mut calls = vec![];
        let mut dispatch =
            |instruction: &l400_rpg_frontend::sql::SqlInstruction,
             scope: &mut l400_rpg_frontend::sql::HostFrame| {
                match instruction.kind() {
                    InstructionKind::Statement(plan) => {
                        assert_eq!(
                            plan.bind(scope).unwrap().parameters[0].text.as_deref(),
                            Some("2.50")
                        );
                        assert_eq!(scope.text("Row.AMOUNT").unwrap(), "2.50");
                        plan.apply_row(scope, &[Some("3.50".into())]).unwrap();
                        calls.push("select");
                    }
                    InstructionKind::Transaction(TransactionControl::Rollback) => {
                        calls.push("rollback");
                    }
                    other => panic!("unexpected SQL instruction: {other:?}"),
                }
                Ok::<_, ()>(())
            };
        if native_mode {
            native
                .execute_with_records(
                    &mut f,
                    &mut records,
                    ExecutionLimits::default(),
                    &mut dispatch,
                )
                .unwrap();
        } else {
            p.execute_with_records(
                &mut f,
                &mut records,
                ExecutionLimits::default(),
                &mut dispatch,
            )
            .unwrap();
        }
        assert_eq!(calls, ["select", "rollback"]);
        assert_eq!(f.text("Total").unwrap(), "3.50");
        assert!(f.text("Row.AMOUNT").is_err());
        // Memory records are not enrolled in SQL rollback, as in the original contract.
        assert_eq!(records.records("Orders").unwrap(), [row("A", "1", "3.50")]);
    }
}

#[test]
fn sql_error_before_update_keeps_the_file_unchanged_in_both_backends() {
    let p = SqlProgram::precompile_with_records(SQL).unwrap();
    let native = compiled::local_record_sql::program(&p).unwrap();
    for native_mode in [false, true] {
        let b = p
            .bind_file_scoped("Orders", Some("Adjust"), "Row", &layout(), &["DEPT", "ID"])
            .unwrap();
        let original = row("A", "1", "2.50");
        let mut records = p
            .bind_records(vec![
                InputFile::from_records(&b, std::slice::from_ref(&original)).unwrap(),
            ])
            .unwrap();
        let mut f = p.host_frame(&BTreeMap::new()).unwrap();
        let mut dispatch = |_: &l400_rpg_frontend::sql::SqlInstruction,
                            _: &mut l400_rpg_frontend::sql::HostFrame| {
            Err::<(), _>("synthetic SQL failure")
        };
        let result = if native_mode {
            native.execute_with_records(
                &mut f,
                &mut records,
                ExecutionLimits::default(),
                &mut dispatch,
            )
        } else {
            p.execute_with_records(
                &mut f,
                &mut records,
                ExecutionLimits::default(),
                &mut dispatch,
            )
        };
        assert!(matches!(
            result,
            Err(l400_rpg_frontend::sql::BodyError::Sql {
                error: "synthetic SQL failure",
                ..
            })
        ));
        assert_eq!(records.records("Orders").unwrap(), [original]);
        assert_eq!(f.text("Total").unwrap(), "0.00");
    }
}
