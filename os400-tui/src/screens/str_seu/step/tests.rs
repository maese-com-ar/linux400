use super::*;
use ratatui::{Terminal, backend::TestBackend};

const C: &str = "int main(void){\nint n = 3;\nint total = 0;\nwhile (n > 0) {\ntotal += n;\nn--;\n}\nreturn total - 6;\n}";
const CL: &str = "PGM\nDCL VAR(&N) TYPE(*INT) LEN(4) VALUE(3)\nDCL VAR(&TOTAL) TYPE(*INT) LEN(4) VALUE(0)\nDOWHILE COND(&N *GT 0)\nCHGVAR VAR(&TOTAL) VALUE(&TOTAL + &N)\nCHGVAR VAR(&N) VALUE(&N - 1)\nENDDO\nSNDPGMMSG MSG(&TOTAL)\nENDPGM";
const COBOL: &str = "identification division.\nprogram-id. step-test.\ndata division.\nworking-storage section.\n01 n pic 9(2) value 3.\n01 amount pic 9(4)v99 value 0.00.\nprocedure division.\nperform until n = 0\nadd 1.20 to amount\nsubtract 1 from n\nend-perform\ndisplay amount\nstop run.";

fn lines(s: &str) -> Vec<String> {
    s.lines().map(str::to_string).collect()
}
fn draw(debug: &mut Debugger, source: &[String], w: u16, h: u16) -> String {
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
    term.draw(|f| debug.render(f, source)).unwrap();
    term.backend()
        .buffer()
        .content()
        .iter()
        .map(|c| c.symbol())
        .collect()
}

#[test]
fn installed_status_row_is_preserved_at_both_terminal_sizes() {
    for (width, height) in [(80, 24), (132, 27)] {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        let source = lines(C);
        let mut d = Debugger::new(&source, "C").unwrap();
        terminal
            .draw(|frame| {
                crate::screens::with_screen_area_override(
                    ratatui::layout::Rect::new(0, 0, width, height - 1),
                    || d.render(frame, &source),
                );
            })
            .unwrap();
        let cells = terminal.backend().buffer().content();
        let rows = cells
            .chunks(width.into())
            .map(|line| line.iter().map(|c| c.symbol()).collect::<String>())
            .collect::<Vec<_>>();
        assert!(rows[0].contains("Ready"));
        assert!(rows[rows.len() - 2].contains("F12=Return"));
        assert!(rows.last().unwrap().trim().is_empty());
        d.key(KeyCode::F(6).into(), source.len());
        assert_eq!(d.run.steps, 1);
    }
}

#[test]
fn breakpoints_stop_before_assignment_on_every_iteration_and_inspect_actual_values() {
    for (kind, s, line, name, expected, preview) in [
        ("CLP", CL, 5, "&TOTAL", "6", "6"),
        ("C", C, 5, "total", "6", "Return 0"),
        ("CBL", COBOL, 9, "AMOUNT", "3.60", "3.60"),
    ] {
        for (width, height) in [(80, 24), (132, 27)] {
            let source = lines(s);
            let mut d = Debugger::new(&source, kind).unwrap();
            d.cursor = line;
            assert!(draw(&mut d, &source, width, height).contains("Ready"));
            d.key(KeyCode::F(9).into(), source.len());
            for iteration in 0..3 {
                d.key(KeyCode::F(5).into(), source.len());
                assert_eq!(d.state(), "Paused", "{kind} {:?}", d.failure);
                assert_eq!(d.run.line(), Some(line));
                assert_eq!(
                    d.run.variables[if kind == "CLP" {
                        "&N"
                    } else if kind == "CBL" {
                        "N"
                    } else {
                        "n"
                    }]
                    .1
                    .text(),
                    (3 - iteration).to_string()
                );
                assert!(draw(&mut d, &source, width, height).contains("> B"));
                d.key(KeyCode::F(6).into(), source.len());
                assert_eq!(d.run.line(), Some(line + 1));
            }
            d.key(KeyCode::F(5).into(), source.len());
            assert_eq!(d.state(), "Completed", "{kind} {:?}", d.failure);
            assert_eq!(d.run.variables[name].1.text(), expected);
            assert_eq!(d.run.output, preview);
            d.key(KeyCode::Tab.into(), source.len());
            let screen = draw(&mut d, &source, width, height);
            assert!(screen.contains(name) && screen.contains(&format!("[{expected}]")));
            let steps = d.run.steps;
            d.key(KeyCode::F(5).into(), source.len());
            assert_eq!(d.run.steps, steps);
        }
    }
}

#[test]
fn safety_limits_block_unsafe_or_unsupported_source_without_running_any_statement() {
    for (lang, source) in [
        (
            "CLP",
            CL.replace("SNDPGMMSG MSG(&TOTAL)", "CALL PGM(QGPL/RISK)"),
        ),
        ("C", C.replace("n--;", "system(\"ignored\");")),
        ("C", C.replace("n--;", "n = f();")),
        ("C", C.replace("n--;", "n = n++ + 2;")),
        ("C", C.replace("n--;", "n = 012;")),
        ("C", C.replace("n--;", "n = 9223372036854775807;")),
        ("CBL", COBOL.replace("display amount", "CALL \"external\".")),
        ("CBL", COBOL.replace("9(4)v99", "9(20)v99")),
        ("CLLE", CL.replace("ENDDO", "")),
        (
            "C",
            C.replace(
                "n--;",
                &format!("n = {}4{};", "(".repeat(25), ")".repeat(25)),
            ),
        ),
        ("C", String::from("x").repeat(65537)),
        ("C", C.replace("n--;", "n--;\u{1b}")),
    ] {
        assert!(
            Debugger::new(&lines(&source), lang).is_err(),
            "{lang} {source}"
        );
    }
}

#[test]
fn check_variable_uses_even_in_unreachable_code_and_initializers() {
    for (lang, source) in [
        ("C", C.replace("int n = 3;", "int n = n;")),
        (
            "C",
            C.replace(
                "return total - 6;",
                "if (n != 0) {\nunused = 1;\n}\nreturn 0;",
            ),
        ),
        ("CL", CL.replace("MSG(&TOTAL)", "MSG(&MISSING)")),
        ("COBOL", COBOL.replace("until n = 0", "until missing = 0")),
    ] {
        assert!(
            matches!(Debugger::new(&lines(&source), lang), Err(e) if e.contains("undefined") || (lang=="CL" && e.contains("Undeclared CL variable &MISSING"))),
            "{source}"
        );
    }
}

#[test]
fn nested_branch_and_loop_transfers_match_the_declared_scalar_subset() {
    let c = C
        .replace(
            "total += n;\nn--;",
            "n--;\nif (n == 2) {\ncontinue;\n} else {\ntotal += n;\n}\nif (n == 0) {\nbreak;\n}",
        )
        .replace("total - 6", "total - 1");
    let cl = "PGM\nDCL VAR(&OK) TYPE(*LGL) VALUE(1)\nDCL VAR(&X) TYPE(*DEC) LEN(6 2) VALUE(1.20)\nIF COND(&OK) THEN(DO)\nCHGVAR VAR(&X) VALUE(&X + 2.40)\nELSE\nCHGVAR VAR(&X) VALUE(0)\nENDDO\nSNDPGMMSG MSG(&X)\nENDPGM";
    let cobol = COBOL.replace(
        "display amount",
        "if amount = 3.60\nmove 4.50 to amount\nelse\nmove 1 to amount\nend-if\ndisplay amount",
    );
    for (lang, source, expected) in [
        ("C", c.as_str(), "Return 0"),
        ("CLLE", cl, "3.60"),
        ("CBLLE", &cobol, "4.50"),
    ] {
        let mut d = Debugger::new(&lines(source), lang).unwrap();
        d.advance(false);
        assert_eq!(d.state(), "Completed", "{lang} {:?}", d.failure);
        assert_eq!(d.run.output, expected);
    }
}

#[test]
fn skipped_comments_cannot_hide_deep_cl_control_flow() {
    let deep = format!(
        "PGM\n{}{}ENDPGM",
        "/* prefix */ DOWHILE COND(&X)\n".repeat(65),
        "ENDDO\n".repeat(65)
    );
    assert!(matches!(Debugger::new(&lines(&deep), "CL"), Err(e) if e.contains("Too many")));
}

#[test]
fn failed_assignment_does_not_modify_the_receiver_or_retry() {
    for (lang, source, name, previous) in [
        (
            "C",
            C.replace("total += n;", "total = 2147483647 + n;"),
            "total",
            "0",
        ),
        (
            "C",
            C.replace("total += n;", "total = n / 0;"),
            "total",
            "0",
        ),
        ("CLP", CL.replace("&TOTAL + &N", "&N / 2"), "&TOTAL", "0"),
        (
            "CBL",
            COBOL.replace("add 1.20 to amount", "add 99999 to amount"),
            "AMOUNT",
            "0.00",
        ),
        (
            "CBL",
            COBOL.replace("add 1.20 to amount", "add 0.001 to amount"),
            "AMOUNT",
            "0.00",
        ),
    ] {
        let mut d = Debugger::new(&lines(&source), lang).unwrap();
        d.advance(false);
        assert_eq!(d.state(), "Failed", "{lang}");
        assert_eq!(d.run.variables[name].1.text(), previous);
        let count = d.run.steps;
        d.advance(true);
        assert_eq!(d.run.steps, count);
    }
}

#[test]
fn small_window_does_not_execute_and_infinite_loop_returns_control() {
    let source = lines(
        &C.replace("n--;", "n += 0;")
            .replace("total += n;", "total += 0;"),
    );
    let mut d = Debugger::new(&source, "C").unwrap();
    assert!(draw(&mut d, &source, 79, 24).contains("80x24"));
    d.key(KeyCode::F(5).into(), source.len());
    assert_eq!(d.run.steps, 0);
    draw(&mut d, &source, 80, 24);
    d.key(KeyCode::F(5).into(), source.len());
    assert_eq!(d.state(), "Failed");
    assert!(d.failure.unwrap().contains("limit"));
}
