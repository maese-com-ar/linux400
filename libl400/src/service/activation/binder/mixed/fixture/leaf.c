/* Own linked canonical-text C leaf shared by the RPG and COBOL branches. */
#include "apply.h"
#include "counter.h"
#include <stdio.h>
#include <limits.h>
typedef struct {int16_t count;} mixed_c_state;
static uint32_t put(l400_service_output_v1 *out,const uint8_t *text,uint32_t n) {
 if(out==NULL || n>out->capacity)return L400_SERVICE_CAPACITY;
 memcpy(out->data,text,n);out->length=n;return 0;
}
static uint32_t integer(l400_service_output_v1 *out,int16_t n) {
 char text[7];int size=snprintf(text,sizeof(text),"%d",(int)n);
 if(size<1 || size>6)return L400_SERVICE_PROVIDER;
 return put(out,(const uint8_t *)text,(uint32_t)size);
}
uint32_t mixed_c_apply_v1(void *raw,const l400_service_call_v1 *call,const l400_service_borrowed_host_v1 *host) {
 mixed_c_state *state=raw;uint32_t rc,closed;int local=0;
 if(!mixed_apply_matches(call))return L400_SERVICE_CONTRACT;
 rc=host->enter(host->context);if(rc!=0)return rc;
 rc=host->work(host->context,1);if(rc!=0)goto done;
 if(state->count==INT16_MAX){rc=L400_SERVICE_PROVIDER;goto done;}
 state->count++;local++;
 if(memcmp(call->inputs[1].data,"FAIL    ",8)==0){rc=L400_SERVICE_PROVIDER;goto done;}
 rc=put(&call->outputs[0],(const uint8_t *)"POSTED  ",8);if(rc!=0)goto done;
 rc=integer(&call->outputs[1],state->count);if(rc!=0)goto done;
 rc=integer(&call->outputs[2],(int16_t)local);if(rc!=0)goto done;
 rc=put(call->result,call->inputs[0].data,call->inputs[0].length);
 done:closed=host->leave(host->context);return rc!=0?rc:closed;
}
uint32_t mixed_c_counter_v1(void *raw,const l400_service_call_v1 *call,const l400_service_borrowed_host_v1 *host) {
 mixed_c_state *state=raw;uint32_t rc,closed;
 if(!mixed_counter_matches(call))return L400_SERVICE_CONTRACT;
 rc=host->enter(host->context);if(rc!=0)return rc;
 rc=host->work(host->context,1);if(rc==0)rc=integer(call->result,state->count);
 closed=host->leave(host->context);return rc!=0?rc:closed;
}
