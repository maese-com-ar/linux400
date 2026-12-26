use l400_rpg_frontend::cobol_sql::CobolSqlProgram;
use std::io::Write;
use std::process::{Command, Stdio};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
const SOURCE: &str = include_str!("../examples/sql_dml.cob");
#[test]
fn precompiler_exposes_existing_borrowed_context_and_entry_header() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_cobol-sql"))
        .args(["--prefix", "CSDML", "--part", "header"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(SOURCE.as_bytes())
        .unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let header = String::from_utf8(result.stdout).unwrap();
    assert!(header.contains("l400_cobsql_context_v1"));
    assert!(header.contains("COBSQLDML(const l400_cobsql_context_v1 **context)"));
}

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "l400-cobsql-producer-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
fn compiler(source: &Path, output: &Path, prefix: &str) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cobol-sql-compile"));
    command
        .args(["--prefix", prefix, "--source"])
        .arg(source)
        .arg("--out-dir")
        .arg(output);
    command
}

#[test]
fn entry_name_is_source_owned_and_header_does_not_change_existing_contract() {
    let program = CobolSqlProgram::precompile(SOURCE, "CSDML").unwrap();
    assert_eq!(program.c_entry_symbol().unwrap(), "COBSQLDML");
    let before = program.contract();
    let header = program.c_header().unwrap();
    assert!(header.contains("COBSQLDML(const l400_cobsql_context_v1 **context)"));
    assert!(header.contains("csdml_sql_step(const l400_cobsql_context_v1 *"));
    assert_eq!(program.contract(), before);
    assert!(program.c_source().contains("L400_COBSQL_CONTEXT_V1_H"));
    for name in ["BAD-NAME", "'quoted'", "int", "l400_reserved"] {
        let source = SOURCE.replace("COBSQLDML", name);
        let program = CobolSqlProgram::precompile(&source, "CSDML").unwrap();
        assert!(program.c_entry_symbol().is_err(), "{name}");
        // The old generated-source path still exists for manual compilation.
        assert!(!program.generated_source().is_empty());
    }
    assert!(
        CobolSqlProgram::precompile(&SOURCE.replace("COBSQLDML", "csdml_sql_step"), "CSDML")
            .is_err()
    );
}

#[test]
fn relative_tool_paths_resolve_from_the_callers_directory() {
    let scratch = Scratch::new();
    let source = scratch.0.join("input.cob");
    fs::write(&source, SOURCE).unwrap();
    fs::create_dir(scratch.0.join("tools")).unwrap();
    std::os::unix::fs::symlink("/bin/false", scratch.0.join("tools/cobc")).unwrap();
    let output = scratch.0.join("failed");
    let result = compiler(&source, &output, "CSDML")
        .current_dir(&scratch.0)
        .args(["--cobc", "tools/cobc"])
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("cobc failed"),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(output.join("cobc.stderr").is_file());
    assert!(!output.join("BUILD_OK").exists());
}

#[test]
fn malformed_sources_options_or_unsupported_entry_create_no_output() {
    let scratch = Scratch::new();
    let source = scratch.0.join("input.cob");
    let output = scratch.0.join("not-created");
    for text in [
        SOURCE.replace("COBSQLDML", "BAD-NAME"),
        SOURCE.replace("end-exec", "END-BAD"),
        "x".repeat(65537),
    ] {
        fs::write(&source, text).unwrap();
        let result = compiler(&source, &output, "CSDML").output().unwrap();
        assert!(!result.status.success());
        assert!(!output.exists());
    }
    fs::write(&source, SOURCE).unwrap();
    for extra in [
        vec!["--unknown", "x"],
        vec!["--prefix", "OTHER"],
        vec!["--nm", ""],
    ] {
        let result = compiler(&source, &output, "CSDML")
            .args(extra)
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert!(!output.exists());
    }
}

#[test]
fn existing_output_and_user_files_are_never_overwritten_or_cleaned() {
    let scratch = Scratch::new();
    let source = scratch.0.join("input.cob");
    fs::write(&source, SOURCE).unwrap();
    let output = scratch.0.join("existing");
    fs::create_dir(&output).unwrap();
    fs::write(output.join("keep"), b"unique").unwrap();
    let result = compiler(&source, &output, "CSDML")
        .arg("--cobc")
        .arg("/not-a-compiler")
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert_eq!(fs::read(output.join("keep")).unwrap(), b"unique");
    assert_eq!(fs::read_dir(&output).unwrap().count(), 1);
}

#[test]
fn compiler_failure_preserves_logs_and_cannot_claim_build_success() {
    let scratch = Scratch::new();
    let source = scratch.0.join("input.cob");
    // SOURCE is also a valid namespace: original/generated filenames must differ.
    let text = SOURCE.replace("CSDML-STATUS", "SOURCE-STATUS");
    fs::write(&source, &text).unwrap();
    let output = scratch.0.join("failed");
    let result = compiler(&source, &output, "SOURCE")
        .args(["--cobc", "/bin/false"])
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(!output.join("BUILD_OK").exists());
    assert_eq!(fs::read_to_string(output.join("source.cob")).unwrap(), text);
    assert!(
        fs::read_to_string(output.join("program.cob"))
            .unwrap()
            .contains("PROCEDURE DIVISION USING SOURCE-CONTEXT")
    );
    assert!(output.join("cobc.stderr").is_file());
    let again = compiler(&source, &output, "SOURCE").output().unwrap();
    assert!(!again.status.success());
    assert!(!output.join("BUILD_OK").exists());
}

#[test]
fn success_exit_without_an_object_is_not_a_successful_build() {
    let scratch = Scratch::new();
    let source = scratch.0.join("input.cob");
    fs::write(&source, SOURCE).unwrap();
    let output = scratch.0.join("fake");
    let result = compiler(&source, &output, "CSDML")
        .args(["--cobc", "/bin/true", "--cc", "/bin/true"])
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(!output.join("BUILD_OK").exists());
}

#[cfg(feature = "native-cobol-producer-tests")]
#[test]
fn actual_archive_links_a_c_caller_with_exact_borrowed_context_and_decimal() {
    let scratch = Scratch::new();
    let source = scratch.0.join("input.cob");
    let text = include_str!("../examples/sql_producer.cob");
    fs::write(&source, text).unwrap();
    let output = scratch.0.join("native");
    let result = compiler(&source, &output, "CPROD").output().unwrap();
    assert!(
        result.status.success(),
        "{}\n{}\n{}",
        String::from_utf8_lossy(&result.stderr),
        fs::read_to_string(output.join("cobc.stderr")).unwrap_or_default(),
        fs::read_to_string(output.join("cc.stderr")).unwrap_or_default()
    );
    let program = CobolSqlProgram::precompile(text, "CPROD").unwrap();
    assert_eq!(
        fs::read_to_string(output.join("cprod.contract")).unwrap(),
        program.contract()
    );
    assert_eq!(
        fs::read_to_string(output.join("program.cob")).unwrap(),
        program.generated_source()
    );
    assert_eq!(
        fs::read_to_string(output.join("bridge.c")).unwrap(),
        program.c_source()
    );
    assert_eq!(
        fs::read_to_string(output.join("cprod.h")).unwrap(),
        program.c_header().unwrap()
    );
    assert!(
        fs::read_to_string(output.join("BUILD_OK"))
            .unwrap()
            .contains("entry_parameter=address-of-context-pointer")
    );
    let mut contract = String::new();
    for b in program.contract().bytes() {
        contract.push_str(&format!("{b},"));
    }
    let client = format!(
        r#"
#include <assert.h>
#include <stdio.h>
#include <string.h>
#include <libcob.h>
#include "cprod.h"
#include "cprod_hosts.h"
static const uint8_t contract[]={{ {contract} }};
static unsigned int calls;
static uint32_t step(void *data,uint32_t index,uint8_t *bytes,uint32_t length){{
    assert(data==&calls && index==0 && length==CPROD_HOSTS_RECORD_BYTES);
    const cprod_hosts_record_v1 *record=(const cprod_hosts_record_v1 *)bytes;
    uint8_t amount[80]={{0}};uint32_t needed=0;
    assert(cprod_hosts_get_H0(record,amount,sizeof(amount)-1,&needed)==0);
    assert(needed==19 && !strcmp((const char*)amount,"9007199254740992.13"));
    assert(cprod_hosts_get_H1(record,amount,sizeof(amount)-1,&needed)==0);
    amount[needed]=0;assert(!strcmp((const char*)amount,"00000"));
    calls++;return 0;
}}
int main(void){{
    cob_init(0,NULL);
    l400_cobsql_context_v1 context={{1,contract,sizeof(contract),&calls,step}};
    const l400_cobsql_context_v1 *borrowed=&context;
    assert(COBSQLPRODUCER(&borrowed)==0 && calls==1);
    context.contract_length--;
    assert(COBSQLPRODUCER(&borrowed)==7 && calls==1);
    context.contract_length++;context.abi_version=2;
    assert(COBSQLPRODUCER(&borrowed)==7 && calls==1);
    puts("COBSQL2_NATIVE_PRODUCER_OK 9007199254740992.13; mismatched contract/ABI rejected");
    return 0;
}}
"#
    );
    let c = scratch.0.join("caller.c");
    let binary = scratch.0.join("caller");
    fs::write(&c, client).unwrap();
    let mut cc = Command::new(std::env::var_os("CC").unwrap_or("cc".into()));
    cc.args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-pedantic"])
        .arg(&c)
        .arg("-I")
        .arg(&output);
    if let Some(include) = std::env::var_os("L400_COBOL_INCLUDEDIR") {
        cc.arg("-I").arg(include);
    }
    cc.arg(output.join("libcprod.a"));
    if let Some(libdir) = std::env::var_os("L400_COBOL_LIBDIR") {
        cc.arg("-L").arg(libdir);
    }
    let linked = cc.arg("-lcob").arg("-o").arg(&binary).output().unwrap();
    assert!(
        linked.status.success(),
        "{}",
        String::from_utf8_lossy(&linked.stderr)
    );
    let result = Command::new(binary).output().unwrap();
    eprint!("{}", String::from_utf8_lossy(&result.stderr));
    println!("{}", String::from_utf8_lossy(&result.stdout));
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(String::from_utf8_lossy(&result.stdout).contains("COBSQL2_NATIVE_PRODUCER_OK"));
}
