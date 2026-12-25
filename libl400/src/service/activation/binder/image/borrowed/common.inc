/* Own freestanding fixture: no hidden state, I/O, dependencies or initializers. */
#include "l400_service_image_v1.h"
#include <stddef.h>
#ifndef INIT_STATUS
#define INIT_STATUS 0
#endif
#ifndef DISPOSE_STATUS
#define DISPOSE_STATUS 0
#endif
void *memcpy(void *out,const void *in,size_t n) {
    unsigned char *o=out;const unsigned char *i=in;
    for(size_t k=0;k<n;k++)o[k]=i[k];
    return out;
}
int memcmp(const void *a,const void *b,size_t n) {
    const unsigned char *x=a,*y=b;
    for(size_t k=0;k<n;k++)if(x[k]!=y[k])return x[k]<y[k]?-1:1;
    return 0;
}
typedef struct { int16_t total,count; uint32_t cookie; } private_state;
uint32_t l400_service_state_init_v1(void *raw,uint32_t length) {
    private_state *s=raw;if(!s||length!=sizeof(*s))return L400_SERVICE_STATE;
    s->total=0;s->count=0;s->cookie=0x4c400u;return INIT_STATUS;
}
uint32_t l400_service_state_dispose_v1(void *raw,uint32_t length) {
    private_state *s=raw;
    if(!s||length!=sizeof(*s)||s->cookie!=0x4c400u)return L400_SERVICE_STATE;
    s->cookie=0;return DISPOSE_STATUS;
}
static uint32_t number(l400_service_output_v1 *out,int value) {
    uint8_t rev[6],text[6];unsigned count=0,start=0;
    if(value<0){text[start++]='-';value=-value;}
    do { rev[count++]=(uint8_t)('0'+value%10);value/=10; } while(value);
    if(start+count>out->capacity)return L400_SERVICE_CAPACITY;
    for(unsigned k=0;k<count;k++)text[start+k]=rev[count-k-1];
    memcpy(out->data,text,start+count);out->length=start+count;return 0;
}
uint32_t own_count_v2(void *raw,const l400_service_call_v1 *c,const l400_service_borrowed_host_v1 *h) {
    private_state *s=raw;uint32_t rc,closed;
    if(!counter_matches(c)||!s||s->cookie!=0x4c400u||!h||h->abi_version!=2u)return L400_SERVICE_ARGUMENT;
    rc=h->enter(h->context);if(rc)return rc;
    rc=h->work(h->context,1u);
    if(!rc)rc=number(c->result,s->count);
    closed=h->leave(h->context);return rc?rc:closed;
}
