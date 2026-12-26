//! Local CL completion; tests exercise generated C with explicit runtime stubs.
#[cfg(test)]
mod tests {
    use super::super::{generate_c_entry, parse_file};
    const STUB: &str = r#"
#include <stdio.h>
#include <string.h>
#include <stdlib.h>
static char cpf[8];
static unsigned int outer_finishes;
void l400_sndpgmmsg(const char *s){puts(s);}
unsigned int l400_last_cpf_code(void){return cpf[0]?(unsigned int)strtoul(cpf+3,NULL,10):0;}
void l400_clear_status(void){cpf[0]=0;}
void l400_set_status_cpf(const char *s){snprintf(cpf,sizeof(cpf),"%s",s);}
_Bool l400_status_matches_cpf(const char *s){return cpf[0]&&(!strcmp(s,"CPF0000")||!strcmp(s,cpf));}
unsigned int l400_finish_program(void){outer_finishes++;if(cpf[0]){printf("RETURN:%s\n",cpf);return 1;}return 0;}
_Bool l400_runtime_configured(void){return 0;}
unsigned int l400_command_keywords(const char *c,size_t n,const char *const*k,const char *const*v){(void)c;(void)n;(void)k;(void)v;l400_set_status_cpf("CPF0006");return 6;}
"#;
    fn run(source: &str, module: bool) -> (bool, String) {
        let directory = tempfile::tempdir().unwrap();
        let mut code = generate_c_entry(
            "return.clp",
            &parse_file(source).unwrap(),
            module.then_some("L400CL_RET"),
        );
        if module {
            code = code.replace(
                "int argc = (int)count + 1;",
                "int argc = (int)count + 1; (void)argc;",
            );
            code = code.replace(
                "for (uint32_t i = 0; i < count; i++) argv[i + 1u] = arguments[i];",
                "for (uint32_t i = 0; i < count; i++) { argv[i + 1u] = arguments[i]; }\n    (void)argv[0];",
            );
            code.push_str("\nint main(void){unsigned int code=L400CL_RET(0,NULL); if(outer_finishes){puts(\"WRONG_OUTER_FINISH\");return 9;} printf(\"CALLER_CONTINUED:%u\\n\",code);return (int)code;}\n");
        } else {
            code = code.replace(
                "int main(int argc, char** argv) {",
                "int main(int argc, char** argv) {(void)argc;(void)argv;",
            );
        }
        let source_path = directory.path().join("return.c");
        let binary = directory.path().join("return");
        std::fs::write(&source_path, format!("{STUB}\n{code}")).unwrap();
        let compiled = std::process::Command::new("cc")
            .args(["-std=c11", "-D_GNU_SOURCE", "-Wall", "-Wextra", "-Werror"])
            .arg(&source_path)
            .arg("-o")
            .arg(&binary)
            .output()
            .unwrap();
        assert!(
            compiled.status.success(),
            "{}",
            String::from_utf8_lossy(&compiled.stderr)
        );
        let output = std::process::Command::new(binary).output().unwrap();
        (
            output.status.success(),
            String::from_utf8(output.stdout).unwrap(),
        )
    }
    #[test]
    fn cl_inline_nested_conditions_keep_exact_numeric_arithmetic_and_false_branch() {
        let source = "PGM\nDCL VAR(&N) TYPE(*DEC) LEN(20 2) VALUE(9007199254740992.03)\nIF COND('x' *EQ 'x') THEN(IF COND(&N *GT 9007199254740992.02) THEN(CHGVAR VAR(&N) VALUE(&N + 0.01)))\nIF COND('x' *EQ 'y') THEN(IF COND(1 *EQ 1) THEN(SNDPGMMSG MSG('WRONG')))\nSNDPGMMSG MSG('TOTAL')\nSNDPGMMSG MSG(&N)\nENDPGM\n";
        let (ok, output) = run(source, false);
        assert!(
            ok && output.contains("TOTAL\n9007199254740992.04\n") && !output.contains("WRONG"),
            "{output}"
        );
    }
    #[test]
    fn cl_inline_monmsg_conditional_handler_and_failed_predicate_preserve_cpf() {
        let source = "PGM\nDCL VAR(&C) TYPE(*CHAR) LEN(1)\nDCL VAR(&N) TYPE(*INT) LEN(2) VALUE(0)\nCHGVAR VAR(&C) VALUE('too long')\nMONMSG MSGID(CPF0006) EXEC(IF COND(&N *EQ 0) THEN(IF COND('x' *EQ 'x') THEN(CHGVAR VAR(&N) VALUE(&N + 1))))\nSNDPGMMSG MSG('TOTAL')\nSNDPGMMSG MSG(&N)\nENDPGM\n";
        let (ok, output) = run(source, false);
        assert!(ok && output.contains("TOTAL\n1\n"), "{output}");
        let source = "PGM\nDCL VAR(&C) TYPE(*CHAR) LEN(1)\nIF COND('x' *EQ 'y') THEN(DO)\nDCL VAR(&U) TYPE(*LGL)\nENDDO\nCHGVAR VAR(&C) VALUE('too long')\nMONMSG MSGID(CPF0006) EXEC(IF COND(*NOT &U) THEN(SNDPGMMSG MSG('WRONG')))\nSNDPGMMSG MSG('WRONG_AFTER')\nENDPGM\n";
        let (ok, output) = run(source, false);
        assert!(
            !ok && output.contains("RETURN:CPF0006") && !output.contains("WRONG"),
            "{output}"
        );
    }
    #[test]
    fn cl_inline_nested_transfers_preserve_loop_and_module_caller_boundaries() {
        for transfer in ["RETURN", "LEAVE"] {
            let source = format!(
                "PGM\nDCL VAR(&I) TYPE(*INT) LEN(2) VALUE(0)\nDOWHILE COND(&I *LT 3)\nCHGVAR VAR(&I) VALUE(&I + 1)\nIF COND('x' *EQ 'x') THEN(IF COND(&I *EQ 1) THEN(ITERATE))\nIF COND('x' *EQ 'x') THEN(IF COND(&I *EQ 2) THEN({transfer}))\nSNDPGMMSG MSG('WRONG')\nENDDO\nSNDPGMMSG MSG('AFTER_LOOP')\nENDPGM\n"
            );
            let (ok, output) = run(&source, true);
            assert!(
                ok && output.contains("CALLER_CONTINUED:0") && !output.contains("WRONG"),
                "{transfer}: {output}"
            );
            assert_eq!(
                output.contains("AFTER_LOOP"),
                transfer == "LEAVE",
                "{output}"
            );
        }
    }
    #[test]
    fn cl_loop_nested_leave_and_iterate_target_only_innermost_loop() {
        let source = "PGM\nDCL VAR(&I) TYPE(*INT) LEN(2) VALUE(0)\nDCL VAR(&J) TYPE(*INT) LEN(2) VALUE(0)\nDCL VAR(&N) TYPE(*INT) LEN(2) VALUE(0)\nDOWHILE COND(&I *LT 3)\nCHGVAR VAR(&I) VALUE(&I + 1)\nIF COND(&I *EQ 2) THEN(ITERATE)\nCHGVAR VAR(&N) VALUE(&N + 1)\nCHGVAR VAR(&J) VALUE(0)\nDOUNTIL COND(&J *GE 3)\nCHGVAR VAR(&J) VALUE(&J + 1)\nIF COND(&J *EQ 2) THEN(LEAVE)\nCHGVAR VAR(&N) VALUE(&N + 10)\nENDDO\nENDDO\nSNDPGMMSG MSG('TOTAL')\nSNDPGMMSG MSG(&N)\nENDPGM\n";
        let (ok, output) = run(source, false);
        assert!(ok && output.contains("TOTAL\n22\n"), "{output}");
        for command in ["LEAVE", "ITERATE"] {
            let source = format!(
                "PGM\nDCL VAR(&S) TYPE(*CHAR) LEN(4) VALUE('loop')\nDOWHILE COND(&S *EQ 'loop')\nCHGVAR VAR(&S) VALUE('done')\nIF COND(1 *EQ 1) THEN(DO)\n{command}\nENDDO\nSNDPGMMSG MSG('WRONG')\nENDDO\nSNDPGMMSG MSG('DONE')\nENDPGM\n"
            );
            let (ok, output) = run(&source, false);
            assert!(
                ok && output.contains("DONE") && !output.contains("WRONG"),
                "{command}: {output}"
            );
        }
    }
    #[test]
    fn cl_loop_monmsg_handlers_control_lexical_loop_and_unhandled_errors_still_fail() {
        for command in ["LEAVE", "ITERATE"] {
            for compound in [false, true] {
                let fail = "CHGVAR VAR(&C) VALUE('too long')\n";
                let fail = if compound {
                    format!("IF COND(1 *EQ 1) THEN(DO)\n{fail}ENDDO\n")
                } else {
                    fail.into()
                };
                let source = format!(
                    "PGM\nDCL VAR(&C) TYPE(*CHAR) LEN(1)\nDCL VAR(&I) TYPE(*INT) LEN(2) VALUE(0)\nDOWHILE COND(&I *LT 3)\nCHGVAR VAR(&I) VALUE(&I + 1)\n{fail}MONMSG MSGID(CPF0006) EXEC({command})\nSNDPGMMSG MSG('WRONG')\nENDDO\nSNDPGMMSG MSG('COUNT')\nSNDPGMMSG MSG(&I)\nENDPGM\n"
                );
                let (ok, output) = run(&source, false);
                let expected = if command == "LEAVE" { "1" } else { "3" };
                assert!(
                    ok && output.contains(&format!("COUNT\n{expected}\n"))
                        && !output.contains("WRONG"),
                    "{command}/{compound}: {output}"
                );
            }
        }
        let (ok, output) = run(
            "PGM\nDCL VAR(&C) TYPE(*CHAR) LEN(1)\nDOWHILE COND(1 *EQ 1)\nCHGVAR VAR(&C) VALUE('too long')\nLEAVE\nENDDO\nSNDPGMMSG MSG('WRONG')\nENDPGM\n",
            false,
        );
        assert!(
            !ok && output.contains("RETURN:CPF0006") && !output.contains("WRONG"),
            "{output}"
        );
    }
    #[test]
    fn cl_loop_module_leave_iterate_and_return_keep_caller_live() {
        let (ok, output) = run(
            "PGM\nDCL VAR(&I) TYPE(*INT) LEN(2) VALUE(0)\nDOWHILE COND(&I *LT 3)\nCHGVAR VAR(&I) VALUE(&I + 1)\nIF COND(&I *EQ 1) THEN(ITERATE)\nLEAVE\nENDDO\nSNDPGMMSG MSG('COUNT')\nSNDPGMMSG MSG(&I)\nRETURN\nSNDPGMMSG MSG('WRONG')\nENDPGM\n",
            true,
        );
        assert!(
            ok && output.contains("COUNT\n2\n")
                && output.contains("CALLER_CONTINUED:0")
                && !output.contains("WRONG"),
            "{output}"
        );
    }
    #[test]
    fn cl_return_exits_current_program_from_plain_if_loop_and_monitored_compound() {
        for body in [
            "RETURN",
            "IF COND(1 *EQ 1) THEN(RETURN)",
            "DOWHILE COND(1 *EQ 1)\nRETURN\nENDDO",
            "IF COND(1 *EQ 1) THEN(DO)\nRETURN\nENDDO\nMONMSG MSGID(CPF0006) EXEC(SNDPGMMSG MSG('WRONG_HANDLER'))",
        ] {
            let source =
                format!("PGM\nSNDPGMMSG MSG('BEFORE')\n{body}\nSNDPGMMSG MSG('AFTER')\nENDPGM\n");
            let (ok, output) = run(&source, false);
            assert!(
                ok && output.contains("BEFORE")
                    && !output.contains("AFTER")
                    && !output.contains("WRONG_HANDLER"),
                "{body}: {output}"
            );
        }
        let (ok, output) = run(
            "PGM\nIF COND(1 *EQ 0) THEN(RETURN)\nSNDPGMMSG MSG('CONTINUED')\nENDPGM\n",
            false,
        );
        assert!(ok && output.contains("CONTINUED"), "{output}");
    }
    #[test]
    fn cl_return_command_and_program_monitor_handlers_finish_without_following_effects() {
        for source in [
            "PGM\nDCL VAR(&A) TYPE(*CHAR) LEN(1)\nCHGVAR VAR(&A) VALUE('too long')\nMONMSG MSGID(CPF0006) EXEC(RETURN)\nSNDPGMMSG MSG('AFTER')\nENDPGM\n",
            "PGM\nDCL VAR(&A) TYPE(*CHAR) LEN(1)\nMONMSG MSGID(CPF0006) EXEC(RETURN)\nCHGVAR VAR(&A) VALUE('too long')\nSNDPGMMSG MSG('AFTER')\nENDPGM\n",
        ] {
            let (ok, output) = run(source, false);
            assert!(ok && !output.contains("AFTER"), "{output}");
        }
        let (ok, output) = run(
            "PGM\nDCL VAR(&A) TYPE(*CHAR) LEN(1)\nCHGVAR VAR(&A) VALUE('too long')\nRETURN\nSNDPGMMSG MSG('AFTER')\nENDPGM\n",
            false,
        );
        assert!(
            !ok && output.contains("RETURN:CPF0006") && !output.contains("AFTER"),
            "{output}"
        );
    }
    #[test]
    fn cl_return_module_keeps_caller_and_exact_error_without_outer_completion() {
        let (ok, output) = run("PGM\nRETURN\nSNDPGMMSG MSG('AFTER')\nENDPGM\n", true);
        assert!(
            ok && output.contains("CALLER_CONTINUED:0")
                && !output.contains("AFTER")
                && !output.contains("WRONG_OUTER_FINISH"),
            "{output}"
        );
        let (ok, output) = run(
            "PGM\nDCL VAR(&A) TYPE(*CHAR) LEN(1)\nCHGVAR VAR(&A) VALUE('too long')\nRETURN\nENDPGM\n",
            true,
        );
        assert!(
            !ok && output.contains("CALLER_CONTINUED:6") && !output.contains("WRONG_OUTER_FINISH"),
            "{output}"
        );
    }
}
