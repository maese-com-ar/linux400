//! Bounded text copies for the C backend's current storage, not a typed ABI.
pub(super) const C_SOURCE: &str = r#"
static inline int l400_cl_utf8(const char *value,size_t length) {
    size_t i=0;
    while(i<length) {
        unsigned char lead=(unsigned char)value[i++];
        if(lead<128) continue;
        unsigned int cp=0;size_t extra=0;
        if(lead>=0xc2 && lead<=0xdf) {cp=lead&31;extra=1;}
        else if(lead>=0xe0 && lead<=0xef) {cp=lead&15;extra=2;}
        else if(lead>=0xf0 && lead<=0xf4) {cp=lead&7;extra=3;}
        else return 0;
        if(extra>length-i) return 0;
        for(size_t j=0;j<extra;j++) {
            unsigned char next=(unsigned char)value[i++];
            if((next&0xc0)!=0x80) return 0;
            cp=(cp<<6)|(next&63);
        }
        if((extra==1 && cp<128) || (extra==2 && cp<2048) || (extra==3 && cp<65536)
            || cp>0x10ffff || (cp>=0xd800 && cp<=0xdfff)) return 0;
    }
    return 1;
}
static inline int l400_cl_decimal_value(const char *value,unsigned int precision,unsigned int scale) {
    if(precision<1 || precision>63 || scale>precision) return 0;
    const char *p=value;if(*p=='+' || *p=='-')p++;
    const char *integer=p;
    while(*p>='0' && *p<='9')p++;
    if(p==integer) return 0;
    const char *significant=integer;
    while(significant<p && *significant=='0')significant++;
    if((size_t)(p-significant)>precision-scale) return 0;
    if(*p=='.') {
        const char *fraction=++p;
        while(*p>='0' && *p<='9')p++;
        if(p==fraction || (size_t)(p-fraction)>scale) return 0;
    }
    return *p==0;
}
static inline int l400_cl_integer_value(const char *value,unsigned int width) {
    const char *p=value;int negative=*p=='-';if(*p=='+' || *p=='-')p++;
    const char *first=p;
    while(*p>='0' && *p<='9')p++;
    if(first==p || *p!=0) return 0;
    while(first<p && *first=='0')first++;
    const char *limit;
    if(width==2)limit=negative?"32768":"32767";
    else if(width==4)limit=negative?"2147483648":"2147483647";
    else if(width==8)limit=negative?"9223372036854775808":"9223372036854775807";
    else return 0;
    size_t digits=(size_t)(p-first),maximum=strlen(limit);
    return digits<maximum || (digits==maximum && memcmp(first,limit,digits)<=0);
}
static inline int l400_cl_assign_typed(char *output,size_t capacity,const char *value,unsigned int kind,unsigned int width,unsigned int scale) {
    if(!output || !value || !capacity) {l400_set_status_cpf("CPF0006");return 0;}
    size_t length=strlen(value);
    int valid=length<capacity;
    if(kind==1)valid=valid && length<=width && l400_cl_utf8(value,length);
    else if(kind==2)valid=valid && l400_cl_decimal_value(value,width,scale);
    else if(kind==3)valid=valid && l400_cl_integer_value(value,width);
    else if(kind==4)valid=valid && width==1 && scale==0 && length==1 && (value[0]=='0' || value[0]=='1');
    else if(kind!=0)valid=0;
    if(!valid) {l400_set_status_cpf("CPF0006");return 0;}
    memmove(output,value,length+1);
    return 1;
}
static inline int l400_cl_logical_test(const char *value) {
    if(!value || (value[0]!='0' && value[0]!='1') || value[1]!=0) {l400_set_status_cpf("CPF0006");return 0;}
    return value[0]=='1';
}
static inline int l400_cl_assign(char *output,size_t capacity,const char *value) {
    return l400_cl_assign_typed(output,capacity,value,0,0,0);
}
"#;

#[cfg(test)]
pub(super) mod tests {
    use super::super::{generate_c_backend, parse_file};
    use std::os::unix::fs::DirBuilderExt;

    const STUB: &str = r#"
static char cpf[8];
void l400_sndpgmmsg(const char *s){puts(s);}
unsigned int l400_last_cpf_code(void){return cpf[0]?1:0;}
void l400_clear_status(void){cpf[0]=0;}
void l400_set_status_cpf(const char *s){snprintf(cpf,sizeof(cpf),"%s",s);}
_Bool l400_status_matches_cpf(const char *s){return cpf[0]&&(!strcmp(s,"CPF0000")||!strcmp(s,cpf));}
unsigned int l400_finish_program(void){if(cpf[0]){printf("RETURN:%s\n",cpf);return 1;}return 0;}
"#;

    fn execute(code: String, arguments: &[&str]) -> (bool, String) {
        let dir = std::env::temp_dir().join(format!(
            "l400-cl-assignment-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
        let source = dir.join("assignment.c");
        let binary = dir.join("assignment");
        std::fs::write(&source, format!("{code}\n{STUB}")).unwrap();
        let compiled = std::process::Command::new("cc")
            .args(["-std=c11", "-Wall", "-Wextra", "-Werror"])
            .arg(&source)
            .arg("-o")
            .arg(&binary)
            .output()
            .unwrap();
        assert!(
            compiled.status.success(),
            "{}",
            String::from_utf8_lossy(&compiled.stderr)
        );
        let result = std::process::Command::new(binary)
            .args(arguments)
            .output()
            .unwrap();
        std::fs::remove_dir_all(dir).unwrap();
        (
            result.status.success(),
            String::from_utf8(result.stdout).unwrap(),
        )
    }

    pub(in crate::compiler) fn program(source: &str, arguments: &[&str]) -> (bool, String) {
        // The standalone generated program does not use argc/argv without PGM
        // parameters; exercise strict C diagnostics without hiding other warnings.
        let code = generate_c_backend("assignment.clp", &parse_file(source).unwrap()).replace(
            "int main(int argc, char** argv) {",
            "int main(int argc, char** argv) { (void)argc; (void)argv;",
        );
        execute(code, arguments)
    }

    #[test]
    fn bounded_copy_preserves_destination_and_handles_overlap() {
        let code = format!(
            r#"
#include <stdio.h>
#include <string.h>
#include <assert.h>
extern void l400_set_status_cpf(const char*);
extern unsigned int l400_last_cpf_code(void);
extern void l400_clear_status(void);
{}
int main(void) {{
    char value[8]="kept";
    assert(l400_cl_assign(value,sizeof(value),value) && !strcmp(value,"kept"));
    assert(l400_cl_assign(value,sizeof(value),"1234567") && !strcmp(value,"1234567"));
    assert(!l400_cl_assign(value,sizeof(value),"12345678") && !strcmp(value,"1234567"));
    assert(l400_last_cpf_code()!=0); l400_clear_status();
    assert(l400_cl_assign(value,sizeof(value),value+1) && !strcmp(value,"234567"));
    assert(l400_cl_assign(value+1,sizeof(value)-1,value) && !strcmp(value,"2234567"));
    assert(!l400_cl_assign(value,0,"x") && !strcmp(value,"2234567"));
    assert(!l400_cl_assign(value,sizeof(value),NULL) && !strcmp(value,"2234567"));
    assert(!l400_cl_assign(NULL,sizeof(value),"x"));
    l400_clear_status();
    assert(l400_cl_assign(value,3,"é") && strlen(value)==2);
    assert(!l400_cl_assign(value,2,"é") && strlen(value)==2);
    assert(l400_cl_assign(value,sizeof(value),"") && value[0]==0);
    return 0;
}}
"#,
            super::C_SOURCE
        );
        assert!(execute(code, &[]).0);
    }

    #[test]
    fn assignment_overflow_obeys_monitors_and_prevents_later_effects() {
        let long = "x".repeat(1024);
        let source = format!(
            "PGM\nDCL VAR(&A) TYPE(*CHAR) VALUE('kept')\nCHGVAR VAR(&A) VALUE('{long}')\nMONMSG MSGID(CPF0006) EXEC(SNDPGMMSG MSG('HANDLED'))\nIF COND(&A *NE 'kept') THEN(SNDPGMMSG MSG('CORRUPTED') MSGTYPE(*ESCAPE))\nCHGVAR VAR(&A) VALUE(&A)\nSNDPGMMSG MSG(&A)\nENDPGM\n"
        );
        let (success, text) = program(&source, &[]);
        assert!(
            success
                && text.matches("HANDLED").count() == 1
                && text.contains("kept")
                && !text.contains("CORRUPTED"),
            "{text}"
        );
        let unhandled =
            source.replace("MONMSG MSGID(CPF0006) EXEC(SNDPGMMSG MSG('HANDLED'))\n", "");
        let (success, text) = program(&unhandled, &[]);
        assert!(
            !success && text.contains("RETURN:CPF0006") && !text.contains("kept"),
            "{text}"
        );
        let declaration = format!(
            "PGM\nDCL VAR(&A) TYPE(*CHAR) VALUE('{long}')\nSNDPGMMSG MSG('BAD_BODY')\nENDPGM\n"
        );
        let (success, text) = program(&declaration, &[]);
        assert!(
            !success && text.contains("RETURN:CPF0006") && !text.contains("BAD_BODY"),
            "{text}"
        );
    }

    #[test]
    fn program_argument_capacity_is_checked_before_initialization_and_body() {
        let source = "PGM PARM(&A &B)\nDCL VAR(&A) TYPE(*CHAR)\nDCL VAR(&B) TYPE(*CHAR)\nSNDPGMMSG MSG('BODY')\nSNDPGMMSG MSG(&A)\nSNDPGMMSG MSG(&B)\nENDPGM\n";
        let boundary = "x".repeat(1023);
        let long = "x".repeat(1024);
        let (success, text) = program(source, &[&boundary, ""]);
        assert!(success && text.contains(&boundary), "{text}");
        for arguments in [[long.as_str(), "ok"], ["ok", long.as_str()]] {
            let (success, text) = program(source, &arguments);
            assert!(
                !success && text.contains("RETURN:CPF0006") && !text.contains("BODY"),
                "{text}"
            );
        }
    }
    fn logical_program(source: &str, arguments: &[&str]) -> (bool, String) {
        let (ok, text) = program(source, arguments);
        let mut text = text
            .lines()
            .filter(|line| !line.is_empty() && !line.starts_with("[clc] "))
            .collect::<Vec<_>>()
            .join("\n");
        if !text.is_empty() {
            text.push('\n');
        }
        (ok, text)
    }
    #[test]
    fn logical_scalars_validate_exact_domain_before_body_and_skip_supplied_defaults() {
        let source = "PGM PARM(&F)\nDCL VAR(&F) TYPE(*LGL)\nSNDPGMMSG MSG(&F)\nENDPGM\n";
        for value in ["0", "1"] {
            let (ok, text) = logical_program(source, &[value]);
            assert!(ok && text.trim() == value, "{text}");
        }
        let (ok, text) = logical_program(source, &[]);
        assert!(ok && text.trim() == "0", "{text}");
        for value in [
            "", "2", "01", "+1", "-0", "1.0", "true", "*ON", " 1", "1 ", "é",
        ] {
            let (ok, text) = logical_program(source, &[value]);
            assert!(!ok && text == "RETURN:CPF0006\n", "{value:?}: {text}");
        }
        let invalid_default = source.replace("TYPE(*LGL)", "TYPE(*LGL) LEN(1) VALUE('2')");
        let (ok, text) = logical_program(&invalid_default, &["1"]);
        assert!(ok && text.trim() == "1", "{text}");
        let (ok, text) = logical_program(&invalid_default, &[]);
        assert!(!ok && text.contains("RETURN:CPF0006"), "{text}");
    }
    #[test]
    fn logical_assignment_failure_is_atomic_and_arithmetic_result_obeys_domain() {
        let source = "PGM\nDCL VAR(&F) TYPE(*LGL) VALUE(1)\nCHGVAR VAR(&F) VALUE('2')\nMONMSG MSGID(CPF0006) EXEC(SNDPGMMSG MSG(&F))\nCHGVAR VAR(&F) VALUE(&F - 1)\nSNDPGMMSG MSG(&F)\nCHGVAR VAR(&F) VALUE(1 + 1)\nMONMSG MSGID(CPF0006) EXEC(SNDPGMMSG MSG(&F))\nENDPGM\n";
        let (ok, text) = logical_program(source, &[]);
        assert!(ok && text == "1\n0\n0\n", "{text}");
    }
    #[test]
    fn logical_conditions_short_circuit_and_uninitialized_error_never_selects_a_branch() {
        for (value, operator, expected) in [("0", "*AND", "NO"), ("1", "*OR", "YES")] {
            let source = format!(
                "PGM\nDCL VAR(&F) TYPE(*LGL) VALUE({value})\nIF COND(1 *EQ 0) THEN(DO)\nDCL VAR(&U) TYPE(*LGL)\nENDDO\nIF COND(&F {operator} &U) THEN(DO)\nSNDPGMMSG MSG('YES')\nELSE\nSNDPGMMSG MSG('NO')\nENDDO\nENDPGM\n"
            );
            let (ok, text) = logical_program(&source, &[]);
            assert!(ok && text.trim() == expected, "{text}");
        }
        for condition in ["&U", "*NOT &U", "&U *OR (1 *EQ 1)"] {
            let source = format!(
                "PGM\nIF COND(1 *EQ 0) THEN(DO)\nDCL VAR(&U) TYPE(*LGL)\nENDDO\nIF COND({condition}) THEN(DO)\nSNDPGMMSG MSG('WRONG')\nELSE\nSNDPGMMSG MSG('ALSO_WRONG')\nENDDO\nENDPGM\n"
            );
            let (ok, text) = logical_program(&source, &[]);
            assert!(!ok && text == "RETURN:CPF0006\n", "{text}");
        }
    }
    #[test]
    fn logical_bare_conditions_preserve_pretest_loops_and_truth_composition() {
        let source = "PGM\nDCL VAR(&F) TYPE(*LGL) VALUE(1)\nDOWHILE COND(&F)\nSNDPGMMSG MSG('ONCE')\nCHGVAR VAR(&F) VALUE(0)\nENDDO\nDOUNTIL COND(*NOT &F)\nSNDPGMMSG MSG('NEVER')\nENDDO\nIF COND(*NOT &F *AND (1 *EQ 1)) THEN(SNDPGMMSG MSG('TRUE'))\nENDPGM\n";
        let (ok, text) = logical_program(source, &[]);
        assert!(ok && text == "ONCE\nTRUE\n", "{text}");
    }
}
