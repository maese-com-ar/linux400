/* Own preliminary ABI3 root. No I/O, mutable globals or retained host pointers.
   Native state is one private aligned uint32_t supplied by the reviewed host. */
#include <stdint.h>
static uint32_t put(l400_service_output_v1 *o,const uint8_t *text,uint32_t n){
 if(o==NULL || o->data==NULL || n>o->capacity)return L400_SERVICE_CAPACITY;
 for(uint32_t i=0;i<n;++i){o->data[i]=text[i];}
 o->length=n;return 0;
}
static uint32_t number(l400_service_output_v1 *o,uint32_t n){
 uint8_t reverse[5],out[5];uint32_t count=0;
 do{reverse[count++]=(uint8_t)('0'+n%10);n/=10;}while(n!=0 && count<5);
 if(n!=0)return L400_SERVICE_PROVIDER;
 for(uint32_t i=0;i<count;++i){out[i]=reverse[count-i-1];}
 return put(o,out,count);
}
uint32_t l400_service_state_init_v1(void *s,uint32_t n){
 if(s==NULL || n!=sizeof(uint32_t))return L400_SERVICE_STATE;
 *(uint32_t*)s=0;return 0;
}
uint32_t l400_service_state_dispose_v1(void *s,uint32_t n){
 return s!=NULL && n==sizeof(uint32_t)?0:L400_SERVICE_STATE;
}
uint32_t own_prelim_run_v1(void *s,const l400_service_call_v1 *c,const l400_service_resources_host_v1 *h){
 if(s==NULL || h==NULL || h->abi_version!=3 || !res_export_0_matches(c))return L400_SERVICE_CONTRACT;
 uint32_t rc=h->work(h->context,1);if(rc!=0)return rc;
 if(*(uint32_t*)s>=32767)return L400_SERVICE_PROVIDER;
 ++*(uint32_t*)s;
 rc=res_import_0_import(h,c->inputs,c->outputs,c->result);if(rc!=0)return rc;
 return put(&c->outputs[1],(const uint8_t*)"*ON",3);
}
uint32_t own_prelim_count_v1(void *s,const l400_service_call_v1 *c,const l400_service_resources_host_v1 *h){
 if(s==NULL || h==NULL || h->abi_version!=3 || !res_export_1_matches(c))return L400_SERVICE_CONTRACT;
 uint32_t rc=h->work(h->context,1);return rc==0?number(c->result,*(uint32_t*)s):rc;
}
