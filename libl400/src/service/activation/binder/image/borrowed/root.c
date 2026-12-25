#include "run.h"
#include "target.h"
#include "counter.h"
#include "common.inc"
uint32_t own_run_v2(void *raw,const l400_service_call_v1 *c,const l400_service_borrowed_host_v1 *h) {
    private_state *s=raw;uint32_t rc,closed;
    uint8_t note[8],count[6],value[6];
    l400_service_output_v1 outputs[2]={
        {.formal=1,.data=note,.capacity=8,.length=0},
        {.formal=2,.data=count,.capacity=6,.length=0}
    },result={.formal=UINT32_MAX,.data=value,.capacity=6,.length=0};
    if(!run_matches(c)||!s||s->cookie!=0x4c400u||!h||h->abi_version!=2u)return L400_SERVICE_ARGUMENT;
    rc=h->enter(h->context);if(rc)return rc;
    rc=h->work(h->context,1u);if(rc)goto done;
    if(s->count==32767){rc=L400_SERVICE_PROVIDER;goto done;}s->count++;
    for(unsigned i=0;i<2;i++){
        rc=target_import(h,c->inputs,outputs,&result);
        if(rc)goto done;
    }
    if(c->outputs[0].capacity<outputs[0].length||c->outputs[1].capacity<outputs[1].length||c->result->capacity<result.length){rc=L400_SERVICE_CAPACITY;goto done;}
    memcpy(c->outputs[0].data,note,outputs[0].length);c->outputs[0].length=outputs[0].length;
    memcpy(c->outputs[1].data,count,outputs[1].length);c->outputs[1].length=outputs[1].length;
    memcpy(c->result->data,value,result.length);c->result->length=result.length;
done:
    closed=h->leave(h->context);return rc?rc:closed;
}
