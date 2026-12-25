//! Private generated-C comparison helper; no native numeric variable/parameter ABI.
//! Views keep all stored operand digits without allocating expanded exponents.
pub(super) const C_SOURCE: &str = r#"
struct l400_cl_decimal {
    const char *integer, *fraction;
    size_t integer_length, fraction_length, first, digits;
    long long position;
    int negative;
};
static inline int l400_cl_digit(unsigned char c) { return c>='0' && c<='9'; }
static inline int l400_cl_space(unsigned char c) { return c==' ' || (c>=9 && c<=13); }
static inline unsigned char l400_cl_at(const struct l400_cl_decimal *v,size_t i) {
    return (unsigned char)(i<v->integer_length?v->integer[i]:v->fraction[i-v->integer_length]);
}
static inline int l400_cl_parse_decimal(const char *text,struct l400_cl_decimal *out) {
    const char *p=text,*end=text+strlen(text);
    while(p<end && l400_cl_space((unsigned char)*p)) p++;
    while(end>p && l400_cl_space((unsigned char)end[-1])) end--;
    out->negative=0;
    if(p<end && (*p=='-' || *p=='+')) {out->negative=*p=='-';p++;}
    out->integer=p;
    while(p<end && l400_cl_digit((unsigned char)*p)) p++;
    out->integer_length=(size_t)(p-out->integer);
    out->fraction=p;out->fraction_length=0;
    if(p<end && *p=='.') {
        out->fraction=++p;
        while(p<end && l400_cl_digit((unsigned char)*p)) p++;
        out->fraction_length=(size_t)(p-out->fraction);
    }
    out->digits=out->integer_length+out->fraction_length;
    if(!out->digits || out->digits>1000000) return 0;
    long long exponent=0;int exponent_negative=0;
    if(p<end && (*p=='e' || *p=='E')) {
        p++;
        if(p<end && (*p=='-' || *p=='+')) {exponent_negative=*p=='-';p++;}
        const char *begin=p;
        while(p<end && l400_cl_digit((unsigned char)*p)) {
            unsigned int digit=(unsigned char)*p++-'0';
            if(exponent>(1000000-(long long)digit)/10) return 0;
            exponent=exponent*10+digit;
        }
        if(begin==p) return 0;
    }
    if(p!=end) return 0;
    out->first=0;
    while(out->first<out->digits && l400_cl_at(out,out->first)=='0') out->first++;
    if(out->first==out->digits) {out->negative=0;out->position=0;return 1;}
    out->position=(long long)out->integer_length-(long long)out->first+(exponent_negative?-exponent:exponent);
    return 1;
}
static inline int l400_cl_numeric_test(const char *left,const char *right,int operation) {
    struct l400_cl_decimal a,b;
    if(!l400_cl_parse_decimal(left,&a) || !l400_cl_parse_decimal(right,&b)) {
        l400_set_status_cpf("CPF0006");return 0;
    }
    int comparison=0;
    if(a.negative!=b.negative) comparison=a.negative?-1:1;
    else {
        size_t an=a.digits-a.first,bn=b.digits-b.first;
        if(!an || !bn) comparison=an?1:(bn?-1:0);
        else if(a.position!=b.position) comparison=a.position>b.position?1:-1;
        else {
            size_t count=an>bn?an:bn;
            for(size_t i=0;i<count;i++) {
                unsigned char ad=i<an?l400_cl_at(&a,a.first+i):'0';
                unsigned char bd=i<bn?l400_cl_at(&b,b.first+i):'0';
                if(ad!=bd) {comparison=ad>bd?1:-1;break;}
            }
        }
        if(a.negative) comparison=-comparison;
    }
    switch(operation) {
        case 0:return comparison==0; case 1:return comparison!=0;
        case 2:return comparison>0; case 3:return comparison<0;
        case 4:return comparison>=0; case 5:return comparison<=0;
        default:l400_set_status_cpf("CPF0006");return 0;
    }
}
"#;

#[cfg(test)]
mod tests {
    use super::super::{generate_c_backend, parse_file};
    const STUB: &str = r#"
static char cpf[8];
void l400_sndpgmmsg(const char *s){puts(s);}
unsigned int l400_last_cpf_code(void){return cpf[0]?1:0;}
void l400_clear_status(void){cpf[0]=0;}
void l400_set_status_cpf(const char *s){snprintf(cpf,sizeof(cpf),"%s",s);}
_Bool l400_status_matches_cpf(const char *s){return cpf[0]&&(!strcmp(s,"CPF0000")||!strcmp(s,cpf));}
unsigned int l400_finish_program(void){if(cpf[0]){printf("RETURN:%s\n",cpf);return 1;}return 0;}
"#;
    fn execute(source: &str) -> (bool, String) {
        let dir = std::env::temp_dir().join(format!(
            "l400-cl-number-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&dir).unwrap();
        let code = generate_c_backend("numeric.clp", &parse_file(source).unwrap());
        let path = dir.join("test.c");
        std::fs::write(&path, format!("{code}\n{STUB}")).unwrap();
        let binary = dir.join("test");
        let compiled = std::process::Command::new("cc")
            .args(["-Wall", "-Werror"])
            .arg(&path)
            .arg("-o")
            .arg(&binary)
            .output()
            .unwrap();
        assert!(
            compiled.status.success(),
            "{}",
            String::from_utf8_lossy(&compiled.stderr)
        );
        let output = std::process::Command::new(&binary).output().unwrap();
        std::fs::remove_dir_all(dir).unwrap();
        (
            output.status.success(),
            String::from_utf8(output.stdout).unwrap(),
        )
    }
    #[test]
    fn generated_conditions_keep_all_digits_and_numeric_equalities() {
        let source = "PGM\nDCL VAR(&A) TYPE(*DEC) VALUE(9007199254740992.03)\nDCL VAR(&B) TYPE(*DEC) VALUE(9007199254740992.02)\nDCL VAR(&FLAG) TYPE(*CHAR) VALUE(0)\nIF COND(&A *GT &B) THEN(CHGVAR VAR(&FLAG) VALUE(1))\nIF COND(&FLAG *NE '1') THEN(SNDPGMMSG MSG('BAD_TRUE') MSGTYPE(*ESCAPE))\nIF COND(&A *LE &B) THEN(SNDPGMMSG MSG('BAD_ORDER') MSGTYPE(*ESCAPE))\nCHGVAR VAR(&A) VALUE(1.00)\nIF COND(&A *NE 1) THEN(SNDPGMMSG MSG('BAD_EQ') MSGTYPE(*ESCAPE))\nCHGVAR VAR(&A) VALUE(-0.000)\nIF COND(&A *NE 0) THEN(SNDPGMMSG MSG('BAD_ZERO') MSGTYPE(*ESCAPE))\nCHGVAR VAR(&A) VALUE(1e400)\nIF COND(&A *LE 9e399) THEN(SNDPGMMSG MSG('BAD_EXP') MSGTYPE(*ESCAPE))\nCHGVAR VAR(&A) VALUE(-1e-400)\nIF COND(&A *GE 0) THEN(SNDPGMMSG MSG('BAD_SMALL') MSGTYPE(*ESCAPE))\nSNDPGMMSG MSG('EXACT')\nENDPGM\n";
        let (ok, text) = execute(source);
        assert!(ok, "{text}");
        assert!(text.contains("EXACT"));
    }
    #[test]
    fn invalid_conditions_skip_both_branches_and_monitor_once() {
        let source = "PGM\nDCL VAR(&A) TYPE(*DEC) VALUE(bad)\nIF COND(&A *GT 0) THEN(DO)\nSNDPGMMSG MSG('BAD_THEN')\nELSE\nSNDPGMMSG MSG('BAD_ELSE')\nENDDO\nMONMSG MSGID(CPF0006) EXEC(SNDPGMMSG MSG('HANDLED'))\nSNDPGMMSG MSG('AFTER')\nENDPGM\n";
        let (ok, text) = execute(source);
        assert!(ok, "{text}");
        assert!(!text.contains("BAD_"));
        assert_eq!(text.matches("HANDLED").count(), 1);
        assert!(text.contains("AFTER"));
    }
    #[test]
    fn invalid_while_and_until_never_enter_the_body_and_preserve_program_monitors() {
        for kind in ["DOWHILE", "DOUNTIL"] {
            let source = format!(
                "PGM\nDCL VAR(&A) TYPE(*DEC) VALUE(NaN)\nMONMSG MSGID(CPF0006) EXEC(SNDPGMMSG MSG('HANDLED'))\n{kind} COND(&A *GT 0)\nSNDPGMMSG MSG('BAD_BODY')\nENDDO\nSNDPGMMSG MSG('AFTER')\nENDPGM\n"
            );
            let (ok, text) = execute(&source);
            assert!(ok, "{text}");
            assert!(!text.contains("BAD_BODY"));
            assert_eq!(text.matches("HANDLED").count(), 1);
            assert!(text.contains("AFTER"));
        }
    }
    #[test]
    fn uncaught_numeric_error_propagates_without_branch_or_later_effect() {
        let source = "PGM\nDCL VAR(&A) TYPE(*DEC) VALUE(Infinity)\nIF COND(&A *GT 0) THEN(SNDPGMMSG MSG('BAD_THEN'))\nSNDPGMMSG MSG('BAD_AFTER')\nENDPGM\n";
        let (ok, text) = execute(source);
        assert!(!ok);
        assert!(text.contains("RETURN:CPF0006"));
        assert!(!text.contains("BAD_"));
    }
}
