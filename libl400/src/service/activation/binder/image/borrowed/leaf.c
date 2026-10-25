#include "post.h"
#include "counter.h"
#include "common.inc"
uint32_t own_post_v2(void *raw,const l400_service_call_v1 *c,const l400_service_borrowed_host_v1 *h) {
    private_state *s=raw;uint32_t rc,closed,n=0;int delta=0,sign=1,total;
    if(!post_matches(c)||!s||s->cookie!=0x4c400u||!h||h->abi_version!=2u)return L400_SERVICE_ARGUMENT;
    rc=h->enter(h->context);if(rc)return rc;
    rc=h->work(h->context,1u);if(rc)goto done;
    if(c->inputs[0].data[0]=='-'){sign=-1;n++;}
    for(;n<c->inputs[0].length;n++)delta=delta*10+c->inputs[0].data[n]-'0';
    total=s->total+sign*delta;
    if(total< -32768||total>32767||s->count==32767){rc=L400_SERVICE_PROVIDER;goto done;}
    s->total=(int16_t)total;s->count++;
    if(memcmp(c->inputs[1].data,"FAIL    ",8)==0){rc=L400_SERVICE_PROVIDER;goto done;}
    if(c->outputs[0].capacity<8){rc=L400_SERVICE_CAPACITY;goto done;}
    memcpy(c->outputs[0].data,"IMAGE   ",8);c->outputs[0].length=8;
    rc=number(&c->outputs[1],s->count);if(!rc)rc=number(c->result,s->total);
done:
    closed=h->leave(h->context);return rc?rc:closed;
}
