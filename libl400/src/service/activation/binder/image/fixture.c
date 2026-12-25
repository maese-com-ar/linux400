/* Own isolated freestanding provider. No host I/O, libraries or hidden state. */
#include "post.h"
#include "read.h"
#include "l400_service_image_v1.h"
#include <stddef.h>
#ifndef INIT_STATUS
#define INIT_STATUS 0
#endif
#ifndef DISPOSE_STATUS
#define DISPOSE_STATUS 0
#endif
void *memcpy(void *out,const void *in,size_t size) {
    unsigned char *o=out;const unsigned char *i=in;
    for(size_t n=0;n<size;n++)o[n]=i[n];
    return out;
}
int memcmp(const void *left,const void *right,size_t size) {
    const unsigned char *l=left,*r=right;
    for(size_t n=0;n<size;n++)if(l[n]!=r[n])return l[n]<r[n]?-1:1;
    return 0;
}
typedef struct {int16_t total,count;uint32_t cookie;} private_state;
uint32_t l400_service_state_init_v1(void *raw,uint32_t length) {
    private_state *s=raw;if(!s||length!=sizeof(*s))return L400_SERVICE_STATE;
    s->total=0;s->count=0;s->cookie=0x4c400u;
    return INIT_STATUS;
}
uint32_t l400_service_state_dispose_v1(void *raw,uint32_t length) {
    private_state *s=raw;if(!s||length!=sizeof(*s)||s->cookie!=0x4c400u)return L400_SERVICE_STATE;
    s->cookie=0;return DISPOSE_STATUS;
}
static uint32_t number(l400_service_output_v1 *out,int value) {
    /* This freestanding image has no C runtime. Count first, then fill the
       caller's bounded output from the right without scratch buffers. */
    if(value < -32768 || value > 32767)return L400_SERVICE_PROVIDER;
    unsigned magnitude=(unsigned)(value<0 ? -value : value);
    unsigned length=1u+(value<0);
    for(unsigned n=magnitude;n>=10;n/=10)length++;
    if(length>out->capacity)return L400_SERVICE_CAPACITY;
    unsigned i=length;
    do{out->data[--i]=(uint8_t)('0'+magnitude%10);magnitude/=10;}while(magnitude);
    if(value<0)out->data[0]='-';
    out->length=length;
    return 0;
}
uint32_t local_post_v1(void *raw,const l400_service_call_v1 *c) {
    private_state *s=raw;int delta=0,sign=1,total;uint32_t n=0;
    if(!post_matches(c)||!s||s->cookie!=0x4c400u||!c->result||!c->inputs[0].length)return L400_SERVICE_ARGUMENT;
    if(c->inputs[0].data[0]=='-'){sign=-1;n++;}
    for(;n<c->inputs[0].length;n++){uint8_t b=c->inputs[0].data[n];if(b<'0'||b>'9')return L400_SERVICE_INPUT;delta=delta*10+b-'0';}
    total=s->total+sign*delta;
    if(total< -32768||total>32767||s->count==32767)return L400_SERVICE_PROVIDER;
    s->total=(int16_t)total;s->count++;
    if(c->outputs[0].capacity<8)return L400_SERVICE_CAPACITY;
    for(n=0;n<8;n++){uint8_t b=c->inputs[1].data[n];c->outputs[0].data[n]=(b>='a'&&b<='z')?b-32:b;}
    c->outputs[0].length=8;
    if(number(&c->outputs[1],s->count))return L400_SERVICE_CAPACITY;
    return number(c->result,s->total);
}
uint32_t local_read_v1(void *raw,const l400_service_call_v1 *c) {
    private_state *s=raw;
    if(!read_matches(c)||!s||s->cookie!=0x4c400u||!c->result)return L400_SERVICE_ARGUMENT;
    return number(c->result,s->total);
}
