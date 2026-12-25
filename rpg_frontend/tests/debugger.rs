use l400_rpg_frontend::{
    ExecutionLimits, Program,
    debug::{Breakpoint, Command, Options, Reason, Status},
};
use std::{
    collections::BTreeMap,
    io::Write,
    process::{Command as Process, Stdio},
};
const SOURCE: &str = include_str!("../examples/debug_values.rpgle");
#[test]
fn single_step_observes_actual_reference_aliases_locals_exact_values_and_stack() {
    let p = Program::compile(SOURCE).unwrap();
    let mut stops = vec![];
    let r = p
        .debug(&BTreeMap::new(), &Options::default(), |s| {
            stops.push(s.clone());
            Command::StepInto
        })
        .unwrap();
    assert_eq!(r.status, Status::Completed);
    assert_eq!(r.globals.text("N").unwrap(), "3");
    assert_eq!(r.globals.text("Total").unwrap(), "9007199254740992.05");
    assert_eq!(stops.len(), 4);
    assert_eq!(stops[0].reason, Reason::Entry);
    assert_eq!(stops[1].site.procedure.as_deref(), Some("COMPUTE"));
    assert_eq!(stops[1].stack.len(), 2);
    assert_eq!(stops[1].stack[1].call_site.unwrap().line, 5);
    assert!(stops[1].variables["ARG"].aliases.contains(&"N".into()));
    assert!(stops[1].variables["PRICE"].local);
    assert_eq!(stops[1].variables["PRICE"].text, "9007199254740992.03");
    assert_eq!(stops[2].globals["N"].text, "2");
    assert_eq!(stops[2].variables["ARG"].text, "2");
    assert!(!stops[3].variables.contains_key("PRICE"));
    assert_eq!(stops[3].stack.len(), 1);
}
#[test]
fn next_skips_calls_but_explicit_callee_breakpoints_still_stop() {
    let p = Program::compile(SOURCE).unwrap();
    let mut lines = vec![];
    p.debug(&BTreeMap::new(), &Options::default(), |s| {
        lines.push(s.site.location.line);
        Command::StepOver
    })
    .unwrap();
    assert_eq!(lines, [5, 6]);
    let mut reasons = vec![];
    let opts = Options {
        breakpoints: vec![Breakpoint {
            line: 12,
            column: None,
        }],
        ..Default::default()
    };
    p.debug(&BTreeMap::new(), &opts, |s| {
        reasons.push((s.site.location.line, s.reason));
        Command::StepOver
    })
    .unwrap();
    assert_eq!(
        reasons,
        [
            (5, Reason::Entry),
            (12, Reason::Breakpoint),
            (13, Reason::Step),
            (6, Reason::Step)
        ]
    );
}
#[test]
fn step_out_waits_for_original_ancestor_not_a_reused_depth_sibling() {
    let source = "**free\ndcl-s R int(5);\nR=Outer()+Sibling();\nR+=1;\ndcl-proc Outer;dcl-pi *n int(5);end-pi;return Inner();end-proc;\ndcl-proc Inner;dcl-pi *n int(5);end-pi;return 1;end-proc;\ndcl-proc Sibling;dcl-pi *n int(5);end-pi;return 2;end-proc;";
    let p = Program::compile(source).unwrap();
    let mut seen = vec![];
    let options = Options {
        stop_at_entry: false,
        breakpoints: vec![Breakpoint {
            line: 6,
            column: None,
        }],
        ..Default::default()
    };
    let r = p
        .debug(&BTreeMap::new(), &options, |s| {
            seen.push(s.clone());
            Command::StepOut
        })
        .unwrap();
    assert_eq!(r.status, Status::Completed);
    assert_eq!(r.globals.text("R").unwrap(), "4");
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[0].site.procedure.as_deref(), Some("INNER"));
    assert_eq!(seen[1].site.location.line, 4);
    assert_eq!(seen[1].stack.len(), 1);
}
#[test]
fn line_breakpoint_can_cover_multiple_statements_and_column_selects_one() {
    let source = "**free\ndcl-s N int(5);\nN=1;N+=2;N+=3;";
    let p = Program::compile(source).unwrap();
    let sites = p.debug_sites();
    assert_eq!(sites.len(), 3);
    let opts = Options {
        stop_at_entry: false,
        breakpoints: vec![Breakpoint {
            line: 3,
            column: Some(sites[1].location.column),
        }],
        ..Default::default()
    };
    let mut values = vec![];
    let r = p
        .debug(&BTreeMap::new(), &opts, |s| {
            values.push(s.variables["N"].text.clone());
            Command::Continue
        })
        .unwrap();
    assert_eq!(values, ["1"]);
    assert_eq!(r.globals.text("N").unwrap(), "6");
    let opts = Options {
        stop_at_entry: false,
        breakpoints: vec![Breakpoint {
            line: 3,
            column: None,
        }],
        ..Default::default()
    };
    let mut count = 0;
    p.debug(&BTreeMap::new(), &opts, |_| {
        count += 1;
        Command::Continue
    })
    .unwrap();
    assert_eq!(count, 3);
}
#[test]
fn recursive_invocations_have_unique_frames_and_out_returns_to_live_parent() {
    let source = "**free\ndcl-s R int(5);\nR=Sum(2);\ndcl-proc Sum;\ndcl-pi *n int(5);N int(5) value;end-pi;\ndcl-s Child int(5);\nif N=0;\nreturn 0;\nendif;\nChild=Sum(N-1);\nreturn Child+N;\nend-proc;";
    let p = Program::compile(source).unwrap();
    let opts = Options {
        stop_at_entry: false,
        breakpoints: vec![Breakpoint {
            line: 8,
            column: None,
        }],
        ..Default::default()
    };
    let mut stops = vec![];
    let r = p
        .debug(&BTreeMap::new(), &opts, |s| {
            stops.push(s.clone());
            Command::StepOut
        })
        .unwrap();
    assert_eq!(r.globals.text("R").unwrap(), "3");
    assert_eq!(stops.len(), 3);
    assert_eq!(stops[0].stack.len(), 4);
    let ids = stops[0]
        .stack
        .iter()
        .map(|f| f.id)
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(ids.len(), 4);
    assert_eq!(stops[1].variables["N"].text, "1");
    assert_eq!(stops[2].variables["N"].text, "2");
}
#[test]
fn shadowed_globals_const_and_reference_parameters_are_readonly_snapshots() {
    let source = "**free\ndcl-s N int(5) inz(7);\ndcl-s Seen int(5);\nObserve(N:N);\ndcl-proc Observe;\ndcl-pi *n;N int(5);C int(5) const;end-pi;\nN+=1;\nSeen=C;\nend-proc;";
    let p = Program::compile(source).unwrap();
    let mut stops = vec![];
    let r = p
        .debug(&BTreeMap::new(), &Options::default(), |s| {
            stops.push(s.clone());
            Command::StepInto
        })
        .unwrap();
    assert_eq!(r.globals.text("Seen").unwrap(), "8");
    let local = &stops[1];
    assert!(local.variables["N"].local);
    assert!(local.variables["C"].readonly);
    assert_eq!(local.variables["C"].aliases, ["C", "N"]);
    assert_eq!(stops[2].variables["C"].text, "8");
    assert_eq!(stops[2].globals["N"].text, "8");
    assert_eq!(stops[1].variables["C"].text, "7");
}
#[test]
fn loops_stop_before_each_condition_and_preserve_normal_execution_budget() {
    let source = "**free\ndcl-s N int(5);\ndow N<2;\nN+=1;\nenddo;\ndou N>=3;\nN+=1;\nenddo;";
    let p = Program::compile(source).unwrap();
    let mut lines = vec![];
    let r = p
        .debug(&BTreeMap::new(), &Options::default(), |s| {
            lines.push(s.site.location.line);
            Command::StepInto
        })
        .unwrap();
    assert_eq!(r.globals.text("N").unwrap(), "3");
    assert_eq!(lines, [3, 4, 3, 4, 3, 7, 6]);
    for steps in 1..15 {
        let limits = ExecutionLimits {
            steps,
            call_depth: 32,
        };
        let ordinary = p.execute_with_limits(&BTreeMap::new(), limits);
        let debug = p
            .debug(
                &BTreeMap::new(),
                &Options {
                    limits,
                    ..Default::default()
                },
                |_| Command::StepInto,
            )
            .unwrap();
        match ordinary {
            Ok(e) => {
                assert_eq!(debug.status, Status::Completed);
                assert_eq!(debug.globals.text("N").unwrap(), e.text("N").unwrap());
            }
            Err(e) => assert_eq!(debug.status, Status::Failed(e)),
        }
    }
}
#[test]
fn stop_and_runtime_error_preserve_only_actual_global_effect_prefix() {
    let source = "**free\ndcl-s N int(5);\nN=4;\nN=40000;\nN=5;";
    let p = Program::compile(source).unwrap();
    let r = p
        .debug(&BTreeMap::new(), &Options::default(), |s| {
            if s.site.location.line == 4 {
                Command::Stop
            } else {
                Command::StepInto
            }
        })
        .unwrap();
    assert_eq!(r.status, Status::Stopped);
    assert_eq!(r.globals.text("N").unwrap(), "4");
    let r = p
        .debug(&BTreeMap::new(), &Options::default(), |_| Command::Continue)
        .unwrap();
    let Status::Failed(e) = r.status else {
        panic!("overflow expected")
    };
    assert_eq!(e.line, 4);
    assert_eq!(r.globals.text("N").unwrap(), "4");
}
#[test]
fn invalid_breakpoints_inputs_and_profiles_do_not_invoke_handler() {
    let p = Program::compile(SOURCE).unwrap();
    for b in [
        Breakpoint {
            line: 3,
            column: None,
        },
        Breakpoint {
            line: 5,
            column: Some(999),
        },
        Breakpoint {
            line: 0,
            column: None,
        },
    ] {
        assert!(
            p.debug(
                &BTreeMap::new(),
                &Options {
                    breakpoints: vec![b],
                    ..Default::default()
                },
                |_| panic!("must not run")
            )
            .is_err()
        );
    }
    assert!(
        p.debug(
            &BTreeMap::from([("Unknown".into(), "1".into())]),
            &Options::default(),
            |_| panic!("must not run")
        )
        .is_err()
    );
    assert!(
        p.debug(
            &BTreeMap::new(),
            &Options {
                breakpoints: vec![
                    Breakpoint {
                        line: 5,
                        column: None
                    };
                    129
                ],
                ..Default::default()
            },
            |_| panic!("must not run")
        )
        .is_err()
    );
}
#[test]
fn fixed_profile_debugger_preserves_physical_columns() {
    let source = include_str!("../examples/column_records.rpgle");
    let p = Program::compile_fixed(source).unwrap();
    let sites = p.debug_sites();
    assert!(sites.iter().all(|s| s.location.column >= 8));
    let mut captured = vec![];
    let r = p
        .debug(&BTreeMap::new(), &Options::default(), |s| {
            captured.push(s.site.location);
            Command::StepInto
        })
        .unwrap();
    assert_eq!(r.status, Status::Completed);
    assert!(!captured.is_empty());
    assert!(
        captured
            .iter()
            .all(|p| sites.iter().any(|s| s.location == *p))
    );
}
fn cli(commands: &[u8], extra: &[&str]) -> std::process::Output {
    let mut p = Process::new(env!("CARGO_BIN_EXE_rpg-debug"))
        .args([
            "--source",
            concat!(env!("CARGO_MANIFEST_DIR"), "/examples/debug_values.rpgle"),
        ])
        .args(extra)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    p.stdin.take().unwrap().write_all(commands).unwrap();
    p.wait_with_output().unwrap()
}
#[test]
fn cli_step_inspect_global_stack_and_next_run_real_interpreter() {
    let out = cli(
        b"print N\nstep\nwhere\nprint Arg\nlocals\nglobal N\nnext\nprint N\ncontinue\n",
        &[],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("ARG INT(5) = \"1\" LOCAL"));
    assert!(text.contains("FRAME COMPUTE"));
    assert!(text.contains("RESULT Completed"));
    assert!(text.contains("9007199254740992.05"));
    assert!(text.contains("N = \"3\""));
}
#[test]
fn cli_unknown_command_inspection_eof_and_quit_do_not_advance() {
    let out = cli(b"N=99\nprint N\nquit\n", &[]);
    assert_eq!(out.status.code(), Some(3));
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("Execution remains paused"));
    assert!(text.contains("N = \"1\""));
    let out = cli(b"", &[]);
    assert_eq!(out.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&out.stdout).contains("Input ended"));
}
#[test]
fn cli_bad_breakpoint_limits_or_long_command_fail_without_completion() {
    for args in [
        vec!["--break", "3"],
        vec!["--depth", "0"],
        vec!["--steps", "0"],
        vec!["--sql"],
    ] {
        let out = cli(b"", &args);
        assert_eq!(out.status.code(), Some(2));
        assert!(!String::from_utf8_lossy(&out.stdout).contains("RESULT Completed"));
    }
    let out = cli(&vec![b'A'; 257], &[]);
    assert_eq!(out.status.code(), Some(2));
    assert!(!String::from_utf8_lossy(&out.stdout).contains("RESULT Completed"));
}
#[test]
fn invalid_limits_precede_input_validation_and_do_not_execute() {
    let p = Program::compile(SOURCE).unwrap();
    let inputs = BTreeMap::from([("MISSING".into(), "1".into())]);
    let limits = ExecutionLimits {
        steps: 0,
        call_depth: 0,
    };
    let ordinary = p.execute_with_limits(&inputs, limits).unwrap_err();
    let observed = p
        .debug(
            &inputs,
            &Options {
                limits,
                ..Default::default()
            },
            |_| panic!("must not execute"),
        )
        .unwrap_err();
    assert_eq!(ordinary, observed);
    assert!(ordinary.message.contains("Execution limits"));
}
