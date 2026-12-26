use l400_rpg_frontend::sql::SqlProgram;
use std::{
    io::Write,
    process::{Command, Stdio},
};

#[test]
fn native_decimal_cell_cannot_be_misread_as_int5_without_canonical_conversion() {
    use l400_rpg_frontend::{
        ExecutionLimits, native,
        sql::{BodyError, InstructionKind},
    };
    fn entry(ctx: &mut native::SqlContext<'_>, _: ExecutionLimits) -> Result<(), BodyError<()>> {
        let value = native::Var::new(native::number(100, 2, native::Site::new(1, 1))?);
        let mut scope = ctx.scope(None, &[native::SqlBinding::decimal("N", &value)])?;
        scope.dispatch(ctx, 0)
    }
    let p =
        SqlProgram::precompile("**free\ndcl-s N int(5) inz(7);exec sql select 1 into :N;").unwrap();
    assert!(matches!(
        p.instructions()[0].kind(),
        InstructionKind::Statement(_)
    ));
    let n = native::NativeSqlProgram::new(&p, &p.native_contract(), entry).unwrap();
    let mut frame = n.host_frame(&std::collections::BTreeMap::new()).unwrap();
    let error = n
        .execute_with(&mut frame, |_, _| {
            panic!("noncanonical host reached dispatch")
        })
        .unwrap_err();
    assert!(matches!(error, BodyError::<()>::Rpg(_)));
    assert_eq!(frame.text("N").unwrap(), "7");
}

#[test]
fn sql_native_emission_is_explicit_deterministic_and_keeps_ordinary_guard() {
    let source = include_str!("../examples/sql_local_hosts.rpgle");
    let program = SqlProgram::precompile(source).unwrap();
    let expected = program.emit_rust_module().unwrap();
    assert_eq!(expected, program.emit_rust_module().unwrap());
    assert!(expected.contains("_scope.dispatch(_ctx,"));
    assert!(expected.contains("_ctx.write_globals("));
    assert!(!expected.contains("SqlProgram::precompile"));
    assert!(!expected.contains("execute_with_limits("));
    for (args, success) in [
        (vec!["--sql"], true),
        (vec![], false),
        (vec!["--sql", "--extra"], false),
    ] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_rpg-rust"))
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        if success || child.try_wait().unwrap().is_none() {
            // The invalid-argument path may already have closed stdin.
            let _ = child.stdin.take().unwrap().write_all(source.as_bytes());
        }
        let output = child.wait_with_output().unwrap();
        assert_eq!(output.status.success(), success);
        if success {
            assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
        } else {
            assert!(output.stdout.is_empty());
            assert!(!output.stderr.is_empty());
        }
    }
}
