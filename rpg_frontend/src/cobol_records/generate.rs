use super::*;
impl Program {
    pub fn c_source(&self) -> String {
        let contract = self
            .contract
            .iter()
            .map(u8::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let version = self.abi_version();
        let sql_gate = if self.sql().is_some() {
            " || !c->sql"
        } else {
            ""
        };
        let sql_field = if self.sql().is_some() {
            "uint32_t (*sql)(void*,uint32_t,unsigned char*,uint32_t);"
        } else {
            ""
        };
        let sql_bridge=self.sql().map(|sql|format!(r#"
uint32_t {prefix}_sql_step(context *c,uint32_t index,unsigned char *record,uint32_t len) {{
 if (!c || c->version!=2 || !c->contract || c->contract_len!=sizeof expected || memcmp(c->contract,expected,sizeof expected) || !c->data || !c->finish || !c->step || !c->sql || !record || index>={count} || len!={len}) return 3;
 return c->sql(c->data,index,record,len);
}}
"#,prefix=sql.prefix().to_ascii_lowercase(),count=sql.sql_program().instructions().len(),len=sql.record().record_len())).unwrap_or_default();
        format!(
            r#"#include <stdint.h>
#include <stddef.h>
#include <string.h>
typedef uint32_t (*step_fn)(void*,uint32_t,unsigned char*,uint32_t,unsigned char*,uint32_t,unsigned char*);
typedef struct {{ uint32_t version; const unsigned char *contract; uint32_t contract_len; void *data; uint32_t (*finish)(void*,int32_t); step_fn step; {sql_field} }} context;
static const unsigned char expected[] = {{{contract}}};
uint32_t l400_cobrec_{entry}_step(context *c,uint32_t op,unsigned char *record,uint32_t len,unsigned char *flags,uint32_t flen,unsigned char *status) {{
 if (!status) return 1;
 if (!c || c->version!={version} || !c->contract || c->contract_len!=sizeof expected || memcmp(c->contract,expected,sizeof expected) || !c->data || !c->finish || !c->step{sql_gate} || !record || !flags || len!={len} || flen!={flags} || op<1 || op>7) {{ memcpy(status,"30",2); return 1; }}
 return c->step(c->data,op,record,len,flags,flen,status);
}}
uint32_t l400_cobrec_{entry}_finish(context *c,int32_t result) {{
 if (!c || c->version!={version} || !c->contract || c->contract_len!=sizeof expected || memcmp(c->contract,expected,sizeof expected) || !c->data || !c->finish || !c->step{sql_gate}) return 1;
 return c->finish(c->data,result);
}}
{sql_bridge}
"#,
            entry = self.entry,
            len = self.length,
            flags = self.flags_length()
        )
    }
}
