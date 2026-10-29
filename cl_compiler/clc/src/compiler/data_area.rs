//! Typed logical/decimal area receipts, without a general public CL storage ABI.
use super::*;

pub(super) fn specification(declaration: &crate::ast::Command) -> Result<(usize, usize), String> {
    let Some(Value::List(values)) = named_param(declaration, "LEN") else {
        return Err(
            "Decimal RTVDTAARA destination requires explicit DCL LEN(precision scale)".into(),
        );
    };
    let numbers: Option<Vec<usize>> = values
        .iter()
        .map(|value| {
            if matches!(value, Value::Variable(_) | Value::List(_)) {
                return None;
            }
            let text = value_to_string(value);
            if !text.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            text.parse().ok()
        })
        .collect();
    let Some(values) = numbers else {
        return Err("Decimal DCL LEN requires literal integers".into());
    };
    if values.len() != 2 || !(1..=63).contains(&values[0]) || values[1] > values[0] {
        return Err("Decimal RTVDTAARA requires precision1..63 and scale0..precision".into());
    }
    Ok((values[0], values[1]))
}

#[cfg(any(not(feature = "llvm-backend"), test))]
pub(super) fn metadata(ast: &crate::ast::Program) -> String {
    let mut result = String::new();
    let mut seen = BTreeSet::new();
    for command in &ast.commands {
        if command.name != "RTVDTAARA" {
            continue;
        }
        let Some(Value::Variable(target)) = named_param(command, "CLVAR") else {
            continue;
        };
        let target = sanitize_c_identifier(target);
        if !seen.insert(target.clone()) {
            continue;
        }
        let declaration=ast.commands.iter().find(|c|c.name=="DCL" && matches!(named_param(c,"VAR"),Some(Value::Variable(v)) if sanitize_c_identifier(v)==target));
        let spec=declaration.filter(|d| matches!(named_param(d,"TYPE"),Some(Value::Keyword(kind)|Value::StringLiteral(kind)) if kind=="*DEC")).and_then(|d|specification(d).ok()).unwrap_or((0,0));
        result.push_str(&format!(
            "\n    enum {{ l400_da_{target}_precision={}, l400_da_{target}_scale={} }};",
            spec.0, spec.1
        ));
    }
    result
}

#[cfg(any(not(feature = "llvm-backend"), test))]
pub(super) const C_SOURCE: &str = r#"
static int l400_cl_area_field(unsigned int column,char *buffer,unsigned int capacity) {
    unsigned int used=0;
    return l400_result_cstring(0,0,column,(unsigned char*)buffer,capacity,&used)==0
        && used<capacity && buffer[used]==0 && memchr(buffer,0,used)==NULL;
}
static inline void l400_cl_logical_area_value(char *output,size_t capacity) {
    char kind[8]={0},length[4]={0},position[4]={0},selected[4]={0},value[2]={0};
    int valid=output && capacity>=2 && l400_cl_area_field(0,kind,sizeof(kind)) && strcmp(kind,"*LGL")==0
        && l400_cl_area_field(1,length,sizeof(length)) && strcmp(length,"1")==0
        && l400_cl_area_field(2,position,sizeof(position)) && strcmp(position,"1")==0
        && l400_cl_area_field(3,selected,sizeof(selected)) && strcmp(selected,"1")==0
        && l400_cl_area_field(4,value,sizeof(value))
        && (value[0]=='0' || value[0]=='1') && value[1]==0;
    if(!valid) {l400_set_status_cpf("CPF0006");return;}
    memcpy(output,value,2);
}
static void l400_cl_decimal_area_value(char *output,size_t capacity,unsigned int precision,unsigned int scale) {
    char kind[8]={0},length[4]={0},position[4]={0},selected[4]={0},value[67]={0},p[4]={0},s[4]={0};
    char expected_p[4],expected_s[4];
    if(capacity>0) output[0]=0;
    snprintf(expected_p,sizeof(expected_p),"%u",precision);
    snprintf(expected_s,sizeof(expected_s),"%u",scale);
    int valid=precision>=1 && precision<=63 && scale<=precision
        && l400_cl_area_field(0,kind,sizeof(kind)) && strcmp(kind,"*DEC")==0
        && l400_cl_area_field(1,length,sizeof(length)) && strcmp(length,expected_p)==0
        && l400_cl_area_field(2,position,sizeof(position)) && strcmp(position,"1")==0
        && l400_cl_area_field(3,selected,sizeof(selected)) && strcmp(selected,expected_p)==0
        && l400_cl_area_field(4,value,sizeof(value))
        && l400_cl_area_field(5,p,sizeof(p)) && strcmp(p,expected_p)==0
        && l400_cl_area_field(6,s,sizeof(s)) && strcmp(s,expected_s)==0;
    if(!valid) { l400_set_status_cpf("CPF0006"); return; }
    const char *digits=value;
    int negative=(*digits=='-'); if(negative) digits++;
    const char *integer=digits;
    while(*digits>='0' && *digits<='9') digits++;
    size_t integer_length=(size_t)(digits-integer);
    valid=valid && integer_length>0 && !(integer_length>1 && *integer=='0');
    if(precision==scale) valid=valid && integer_length==1 && *integer=='0';
    else valid=valid && integer_length<=precision-scale;
    if(scale>0) {
        if(*digits!='.') valid=0;
        else {
            digits++;
            const char *fraction=digits;
            while(*digits>='0' && *digits<='9') digits++;
            valid=valid && (size_t)(digits-fraction)==scale;
        }
    }
    valid=valid && *digits==0 && strlen(value)<capacity;
    int nonzero=0;
    for(const char *v=integer;*v;v++) if(*v>='1' && *v<='9') nonzero=1;
    if(negative && !nonzero) valid=0;
    if(valid) memcpy(output,value,strlen(value)+1);
    else l400_set_status_cpf("CPF0006");
}
"#;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decimal_targets_require_exact_local_specs_and_whole_area() {
        let source = "PGM\nDCL VAR(&V) TYPE(*DEC) LEN(18 2)\nIF COND(1 *EQ 1) THEN(RTVDTAARA DTAARA(QGPL/A) CLVAR(&V))\nENDPGM\n";
        let ast = parse_file(source).unwrap();
        assert!(crate::compiler::data_area_destinations(&ast).is_ok());
        let generated = crate::compiler::generate_c_backend("typed.clp", &ast);
        assert_eq!(
            generated
                .matches("l400_command_keywords_silent(\"RTVDTAARA\"")
                .count(),
            1
        );
        for changed in [
            source.replace("18 2", "18"),
            source.replace("18 2", "0 0"),
            source.replace("18 2", "64 0"),
            source.replace("18 2", "2 3"),
            source.replace("18 2", "18 &N"),
            source.replace("18 2", "18 2 0"),
            source.replace("CLVAR(&V)", "POS(1) CLVAR(&V)"),
            source.replace("CLVAR(&V)", "LEN(18) CLVAR(&V)"),
            source.replace("PGM\n", "PGM PARM(&V)\n"),
            source.replace("DTAARA(QGPL/A)", "DTAARA(&V)"),
        ] {
            match parse_file(&changed) {
                Ok(ast) => assert!(
                    crate::compiler::data_area_destinations(&ast).is_err(),
                    "{changed}"
                ),
                Err(error) => assert_eq!(error.cpf(), "CPF0006"),
            }
        }
    }
    #[test]
    fn c_receipt_validates_canonical_decimal_and_metadata_before_copy() {
        use std::os::unix::fs::DirBuilderExt;
        let dir = std::env::temp_dir().join(format!(
            "l400-cl-decimal-receipt-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
        let source = dir.join("receipt.c");
        let binary = dir.join("receipt");
        let stubs = r#"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <assert.h>
static unsigned int cpf=0;
static const char *fields[7]={"*DEC","18","1","18","-9007199254740992.03","18","2"};
static unsigned int l400_result_cstring(unsigned int t,unsigned int r,unsigned int c,unsigned char*b,unsigned int cap,unsigned int*n) {
    (void)t;(void)r;if(c>=7||!fields[c])return 1;
    *n=(unsigned int)strlen(fields[c]);if(*n>=cap)return 3;memcpy(b,fields[c],*n+1);return 0;
}
static void l400_set_status_cpf(const char*s){assert(strcmp(s,"CPF0006")==0);cpf=6;}
"#;
        let main = r#"
int main(void){
 char out[1024]="stale"; l400_cl_decimal_area_value(out,sizeof(out),18,2);
 assert(cpf==0 && strcmp(out,"-9007199254740992.03")==0);
 const char *bad[]={"","+1.00","01.00","-0.00","1e0","1.0","1.000","NaN"," 1.00","1.00x","10000000000000000.00"};
 for(unsigned int i=0;i<sizeof(bad)/sizeof(bad[0]);i++){fields[4]=bad[i];strcpy(out,"stale");cpf=0;l400_cl_decimal_area_value(out,sizeof(out),18,2);assert(cpf==6&&out[0]==0);}
 fields[4]="1.00";
 for(unsigned int i=0;i<7;i++){const char *old=fields[i];fields[i]=NULL;strcpy(out,"stale");cpf=0;l400_cl_decimal_area_value(out,sizeof(out),18,2);assert(cpf==6&&out[0]==0);fields[i]=old;}
 const char *wrong[]={"*CHAR","17","2","17","1.00","018","3"};
 for(unsigned int i=0;i<7;i++){if(i==4)continue;const char *old=fields[i];fields[i]=wrong[i];cpf=0;l400_cl_decimal_area_value(out,sizeof(out),18,2);assert(cpf==6&&out[0]==0);fields[i]=old;}
 cpf=0;l400_cl_decimal_area_value(out,2,18,2);assert(cpf==6&&out[0]==0);
 char maximum[67]="-0.";memset(maximum+3,'9',63);maximum[66]=0;
 fields[1]="63";fields[3]="63";fields[4]=maximum;fields[5]="63";fields[6]="63";
 cpf=0;l400_cl_decimal_area_value(out,sizeof(out),63,63);assert(cpf==0&&strlen(out)==66&&strcmp(out,maximum)==0);
 fields[0]="*LGL";fields[1]="1";fields[2]="1";fields[3]="1";fields[4]="1";fields[5]=NULL;fields[6]=NULL;
 struct {char flag[2];char canary[5];} logical={"0","SAFE"};
 cpf=0;l400_cl_logical_area_value(logical.flag,sizeof(logical.flag));assert(cpf==0&&!strcmp(logical.flag,"1")&&!strcmp(logical.canary,"SAFE"));
 const char *logical_bad[]={"","2","01","+1","-0","true"," 1","1 ","1.0"};
 for(unsigned int i=0;i<sizeof(logical_bad)/sizeof(logical_bad[0]);i++){fields[4]=logical_bad[i];cpf=0;l400_cl_logical_area_value(logical.flag,2);assert(cpf==6&&!strcmp(logical.flag,"1")&&!strcmp(logical.canary,"SAFE"));}
 fields[4]="0";
 for(unsigned int i=0;i<5;i++){const char *saved=fields[i];fields[i]=NULL;cpf=0;l400_cl_logical_area_value(logical.flag,2);assert(cpf==6&&!strcmp(logical.flag,"1"));fields[i]=saved;}
 const char *logical_wrong[]={"*CHAR","01","2","0","x"};
 for(unsigned int i=0;i<5;i++){const char *saved=fields[i];fields[i]=logical_wrong[i];cpf=0;l400_cl_logical_area_value(logical.flag,2);assert(cpf==6&&!strcmp(logical.flag,"1"));fields[i]=saved;}
 for(unsigned int cap=0;cap<2;cap++){cpf=0;l400_cl_logical_area_value(logical.flag,cap);assert(cpf==6&&!strcmp(logical.flag,"1"));}
 cpf=0;l400_cl_logical_area_value(NULL,2);assert(cpf==6);
 cpf=0;l400_cl_logical_area_value(logical.flag,2);assert(cpf==0&&!strcmp(logical.flag,"0")&&!strcmp(logical.canary,"SAFE"));
 return 0;
}
"#;
        std::fs::write(&source, format!("{stubs}\n{C_SOURCE}\n{main}")).unwrap();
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
        assert!(
            std::process::Command::new(binary)
                .status()
                .unwrap()
                .success()
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
