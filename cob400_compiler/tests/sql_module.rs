use std::{fs, path::Path, process::Command};
fn compiler(source: &Path, out: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_cob400c"));
    c.arg("--input")
        .arg(source)
        .arg("--output")
        .arg(out)
        .env("L400_TOOLCHAIN_ARTIFACT_ONLY", "1")
        .env("COBC", "/bin/false");
    c
}
#[test]
fn sql_program_fixed_include_and_bad_namespace_fail_before_any_output() {
    let d = tempfile::tempdir().unwrap();
    let source = d.path().join("source.cob");
    let out = d.path().join("program");
    fs::write(
        &source,
        include_str!("../../rpg_frontend/examples/sql_producer.cob"),
    )
    .unwrap();
    for extra in [
        vec!["--sql-prefix", "CPROD"],
        vec![
            "--module",
            "--sql-prefix",
            "CPROD",
            "--source-format",
            "fixed",
        ],
        vec!["--module", "--sql-prefix", "CPROD", "--include", "."],
        vec!["--module", "--sql-prefix", "L400"],
    ] {
        let r = compiler(&source, &out).args(extra).output().unwrap();
        assert!(!r.status.success());
        assert!(!out.exists());
        assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1);
    }
}
#[test]
fn standalone_sql_module_requires_artifact_only_and_never_overwrites() {
    let d = tempfile::tempdir().unwrap();
    let s = d.path().join("source.cob");
    let o = d.path().join("module.o");
    fs::write(&s, "bad source").unwrap();
    let r = compiler(&s, &o)
        .env_remove("L400_TOOLCHAIN_ARTIFACT_ONLY")
        .args(["--module", "--sql-prefix", "CPROD"])
        .output()
        .unwrap();
    assert!(!r.status.success());
    assert!(String::from_utf8_lossy(&r.stderr).contains("authenticated source worker"));
    assert!(!o.exists());
    fs::write(&o, "user data").unwrap();
    let r = compiler(&s, &o)
        .args(["--module", "--sql-prefix", "CPROD"])
        .output()
        .unwrap();
    assert!(!r.status.success());
    assert_eq!(fs::read_to_string(o).unwrap(), "user data");
}
#[test]
fn sql_build_failure_does_not_leave_a_catalog_or_output() {
    let d = tempfile::tempdir().unwrap();
    let s = d.path().join("source.cob");
    let o = d.path().join("module.o");
    fs::write(
        &s,
        include_str!("../../rpg_frontend/examples/sql_producer.cob"),
    )
    .unwrap();
    let r = compiler(&s, &o)
        .args(["--module", "--sql-prefix", "CPROD"])
        .output()
        .unwrap();
    assert!(!r.status.success());
    assert!(String::from_utf8_lossy(&r.stderr).contains("cobc failed"));
    assert!(!o.exists());
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1);
}

#[cfg(feature = "native-sql-tests")]
#[test]
fn actual_cob400c_module_links_its_bridge_and_uses_borrowed_context() {
    let scratch = tempfile::tempdir().unwrap();
    let source = scratch.path().join("source.cob");
    let output = scratch.path();
    let module = output.join("compiled.o");
    let text = include_str!("../../rpg_frontend/examples/sql_producer.cob");
    fs::write(&source, text).unwrap();
    let cobc = std::env::var_os("L400_COBOL_COMPILER")
        .expect("native-sql-tests requires configured existing GnuCOBOL");
    let r = compiler(&source, &module)
        .env("COBC", cobc)
        .args(["--module", "--sql-prefix", "CPROD"])
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let bytes = fs::read(&module).unwrap();
    assert!(l400::compiler::native_elf(
        &bytes,
        l400::compiler::NativeArtifact::Module
    ));
    assert_eq!(fs::read_dir(output).unwrap().count(), 2);
    let program = l400_rpg_frontend::cobol_sql::CobolSqlProgram::precompile(text, "CPROD").unwrap();
    fs::write(output.join("cprod.h"), program.c_header().unwrap()).unwrap();
    fs::write(
        output.join("cprod_hosts.h"),
        program.record().c_header("cprod_hosts").unwrap(),
    )
    .unwrap();
    fs::write(
        output.join("l400_format_v1.h"),
        include_str!("../../format_bindings/include/l400_format_v1.h"),
    )
    .unwrap();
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
    puts("COB400C_SQL_MODULE_OK 9007199254740992.13; mismatched contract/ABI rejected");
    return 0;
}}
"#
    );

    let c = output.join("caller.c");
    let binary = output.join("caller");
    fs::write(&c, client).unwrap();
    let mut cc = Command::new("cc");
    cc.args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-pedantic"])
        .arg(&c)
        .arg("-I")
        .arg(output)
        .arg(&module);
    if let Some(i) = std::env::var_os("L400_COBOL_INCLUDEDIR") {
        cc.arg("-I").arg(i);
    }
    if let Some(l) = std::env::var_os("L400_COBOL_LIBDIR") {
        cc.arg("-L").arg(l);
    }
    let r = cc.arg("-lcob").arg("-o").arg(&binary).output().unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let r = Command::new(binary).output().unwrap();
    println!("{}", String::from_utf8_lossy(&r.stdout));
    eprint!("{}", String::from_utf8_lossy(&r.stderr));
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
}

#[cfg(feature = "native-sql-tests")]
#[test]
fn ordinary_free_and_fixed_cobol_module_builds_keep_the_existing_path() {
    let d = tempfile::tempdir().unwrap();
    let free = "identification division.\nprogram-id. PLAIN.\nprocedure division.\nmove 7 to return-code\ngoback.\nend program PLAIN.\n";
    for format in ["free", "fixed"] {
        let source = d.path().join(format!("{format}.cob"));
        let out = d.path().join(format!("{format}.o"));
        let text = if format == "fixed" {
            free.lines()
                .map(|l| format!("       {l}\n"))
                .collect::<String>()
        } else {
            free.into()
        };
        fs::write(&source, text).unwrap();
        let r = compiler(&source, &out)
            .env("COBC", std::env::var_os("L400_COBOL_COMPILER").unwrap())
            .args(["--module", "--source-format", format])
            .output()
            .unwrap();
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
        assert!(l400::compiler::native_elf(
            &fs::read(out).unwrap(),
            l400::compiler::NativeArtifact::Module
        ));
    }
}
