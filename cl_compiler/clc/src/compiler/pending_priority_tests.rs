//! Native generated CL against an in-process keyword transport fixture only.
//! This deliberately does not link libl400 or start a runtime/service/job.
use super::{generate_c_backend, parse_file};

pub(super) fn run(source: &str, configured: bool, rejected: bool) -> (bool, String) {
    let directory = tempfile::tempdir().unwrap();
    let code = generate_c_backend("pending-priority.clp", &parse_file(source).unwrap()).replace(
        "int main(int argc, char** argv) {",
        "int main(int argc, char** argv) { (void)argc; (void)argv;",
    );
    let fixture = format!(
        r#"
static char cpf[8];
void l400_sndpgmmsg(const char *s){{puts(s);}}
unsigned int l400_last_cpf_code(void){{return cpf[0]?1:0;}}
void l400_clear_status(void){{cpf[0]=0;}}
void l400_set_status_cpf(const char *s){{snprintf(cpf,sizeof(cpf),"%s",s);}}
_Bool l400_status_matches_cpf(const char *s){{return cpf[0]&&(!strcmp(s,"CPF0000")||!strcmp(s,cpf));}}
unsigned int l400_finish_program(void){{if(cpf[0]){{printf("RETURN:%s\n",cpf);return 1;}}return 0;}}
_Bool l400_runtime_configured(void){{return {configured};}}
unsigned int l400_command_keywords(const char *command,size_t count,const char *const *keys,const char *const *values){{
    printf("COMMAND:%s:%zu\n",command,count);
    for(size_t i=0;i<count;i++) printf("%s=%s\n",keys[i],values[i]);
    if({rejected}) l400_set_status_cpf("CPF9898");
    return l400_last_cpf_code();
}}
"#,
        configured = u8::from(configured),
        rejected = u8::from(rejected)
    );
    let input = directory.path().join("priority.c");
    let binary = directory.path().join("priority");
    std::fs::write(&input, format!("{code}\n{fixture}")).unwrap();
    let compiled = std::process::Command::new("cc")
        .args(["-std=c11", "-Wall", "-Wextra", "-Werror"])
        .arg(input)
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
fn generated_cl_transports_durable_job_and_priority_variables() {
    let (success, output) = run(
        "PGM\nDCL VAR(&JOB) TYPE(*CHAR) LEN(20) VALUE('18446744073709551614')\nDCL VAR(&PRIORITY) TYPE(*CHAR) LEN(2) VALUE('10')\nCHGJOB JOB(&JOB) JOBPTY(&PRIORITY)\nENDPGM",
        true,
        false,
    );
    assert!(success, "{output}");
    assert_eq!(
        output,
        "[clc] Ejecutando programa CL compilado desde pending-priority.clp\nCOMMAND:CHGJOB:2\nJOB=18446744073709551614\nJOBPTY=10\n"
    );
}

#[test]
fn unavailable_runtime_has_no_local_job_control_fallback() {
    let (success, output) = run("PGM\nCHGJOB JOB(1) JOBPTY(10)\nENDPGM", false, false);
    assert!(!success);
    assert!(output.contains("RETURN:CPF9898"));
    assert!(!output.contains("COMMAND:"));
}

#[test]
fn transport_rejection_propagates_and_is_monitorable() {
    let (success, output) = run("PGM\nCHGJOB JOB(1) JOBPTY(10)\nENDPGM", true, true);
    assert!(!success);
    assert!(output.contains("RETURN:CPF9898"));
    let (success, output) = run(
        "PGM\nCHGJOB JOB(1) JOBPTY(10)\nMONMSG MSGID(CPF9898) EXEC(SNDPGMMSG MSG('rejected'))\nENDPGM",
        true,
        true,
    );
    assert!(success, "{output}");
    assert!(output.ends_with("rejected\n"));
}
