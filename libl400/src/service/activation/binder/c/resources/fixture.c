/* Reviewed own C11 orchestration. State opaque, no main, connection or globals. */
#include "root.h"
#include "step.h"
static uint32_t put(l400_service_output_v1 *o,const uint8_t *v,uint32_t n){
 if(o==NULL || n>o->capacity)return L400_SERVICE_CAPACITY;
 memcpy(o->data,v,n);o->length=n;return 0;
}
static uint32_t body(void *s,const l400_service_call_v1 *c,const l400_service_resources_host_v1 *h,unsigned mode){
 uint8_t amount[34],returned[6],signature[2048];
 l400_service_output_v1 out={1,amount,sizeof amount,71},result={UINT32_MAX,returned,sizeof returned,81};
 uint32_t rc,closed;unsigned i;(void)s;
 if(!own_root_matches(c) || h==NULL || h->abi_version!=L400_SERVICE_RESOURCES_ABI)return L400_SERVICE_CONTRACT;
 rc=h->enter(h->context);if(rc!=0)return rc;
 rc=h->work(h->context,1);if(rc!=0)goto done;
 memset(amount,165,sizeof amount);memset(returned,165,sizeof returned);
 if(mode==1)out.capacity=1;
 if(mode==2 || mode==3){
  l400_service_call_v1 child={L400_SERVICE_RESOURCES_ABI,own_step_signature,(uint32_t)sizeof(own_step_signature)-1u,c->inputs,1,&out,1,&result};
  if(mode==2)child.abi_version=2;
  else {if(child.signature_length>sizeof signature){rc=L400_SERVICE_CONTRACT;goto done;}memcpy(signature,child.signature,child.signature_length);signature[0]^=1;child.signature=signature;}
  rc=h->invoke(h->context,(const uint8_t *)"STEP",4,&child);
 } else rc=own_step_import(h,c->inputs,&out,&result);
 if(rc!=0){
  for(i=0;i<sizeof amount;i++)if(amount[i]!=165){rc=L400_SERVICE_INTERNAL;goto done;}
  for(i=0;i<sizeof returned;i++)if(returned[i]!=165){rc=L400_SERVICE_INTERNAL;goto done;}
  if(out.length!=71 || result.length!=81){rc=L400_SERVICE_INTERNAL;goto done;}
  if(mode==4){rc=put(&c->outputs[0],(const uint8_t *)"0.00",4);if(rc==0)rc=put(c->result,(const uint8_t *)"99",2);}
  goto done;
 }
 rc=put(&c->outputs[0],out.data,out.length);if(rc==0)rc=put(c->result,result.data,result.length);
 done:closed=h->leave(h->context);return rc!=0?rc:closed;
}
uint32_t own_c_resource_root_v1(void *s,const l400_service_call_v1 *c,const l400_service_resources_host_v1 *h){return body(s,c,h,0);}
uint32_t own_c_resource_capacity(void *s,const l400_service_call_v1 *c,const l400_service_resources_host_v1 *h){return body(s,c,h,1);}
uint32_t own_c_resource_wrong_abi(void *s,const l400_service_call_v1 *c,const l400_service_resources_host_v1 *h){return body(s,c,h,2);}
uint32_t own_c_resource_wrong_signature(void *s,const l400_service_call_v1 *c,const l400_service_resources_host_v1 *h){return body(s,c,h,3);}
uint32_t own_c_resource_caught(void *s,const l400_service_call_v1 *c,const l400_service_resources_host_v1 *h){return body(s,c,h,4);}
