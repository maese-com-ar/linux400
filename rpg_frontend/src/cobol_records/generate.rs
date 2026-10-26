use super::*;
impl Program {
    pub fn c_source(&self) -> String {
        let contract = self
            .contract
            .iter()
            .map(u8::to_string)
            .collect::<Vec<_>>()
            .join(",");
        format!(
            r#"#include <stdint.h>
#include <stddef.h>
#include <string.h>
typedef uint32_t (*step_fn)(void*,uint32_t,unsigned char*,uint32_t,unsigned char*,uint32_t,unsigned char*);
typedef struct {{ uint32_t version; const unsigned char *contract; uint32_t contract_len; void *data; uint32_t (*finish)(void*,int32_t); step_fn step; }} context;
static const unsigned char expected[] = {{{contract}}};
uint32_t l400_cobrec_{entry}_step(context *c,uint32_t op,unsigned char *record,uint32_t len,unsigned char *flags,uint32_t flen,unsigned char *status) {{
 if (!status) return 1;
 if (!c || c->version!=1 || !c->contract || c->contract_len!=sizeof expected || memcmp(c->contract,expected,sizeof expected) || !c->data || !c->finish || !c->step || !record || !flags || len!={len} || flen!={flags} || op<1 || op>7) {{ memcpy(status,"30",2); return 1; }}
 return c->step(c->data,op,record,len,flags,flen,status);
}}
uint32_t l400_cobrec_{entry}_finish(context *c,int32_t result) {{
 if (!c || c->version!=1 || !c->contract || c->contract_len!=sizeof expected || memcmp(c->contract,expected,sizeof expected) || !c->data || !c->finish || !c->step) return 1;
 return c->finish(c->data,result);
}}
"#,
            entry = self.entry,
            len = self.length,
            flags = self.flags_length()
        )
    }
}
