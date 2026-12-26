/* Own ABI3 example: compiled as data only by the resource artifact tests.
   The producer never creates a session; STEP is an explicit pinned import. */
#include <stdint.h>
uint32_t l400_service_state_init_v1(void *s,uint32_t n){
 if(s==NULL || n!=sizeof(uint32_t))return L400_SERVICE_STATE;
 *(uint32_t *)s=0;return 0;
}
uint32_t l400_service_state_dispose_v1(void *s,uint32_t n){
 return s!=NULL && n==sizeof(uint32_t)?0:L400_SERVICE_STATE;
}
uint32_t resource_root(void *s,const l400_service_call_v1 *c,const l400_service_resources_host_v1 *h){
 uint32_t rc;
 if(!res_export_0_matches(c) || s==NULL || h==NULL || h->abi_version!=3)return L400_SERVICE_CONTRACT;
 if(*(uint32_t *)s==UINT32_MAX)return L400_SERVICE_PROVIDER;
 rc=h->work(h->context,1);if(rc!=0)return rc;
 ++*(uint32_t *)s;
 return res_import_0_import(h,c->inputs,c->outputs,c->result);
}
