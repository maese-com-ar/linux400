/* Optional isolated producer+consumer fixture. No catalog, job or host I/O. */
#include "fixture_post.h"
#include "fixture_read.h"
#include "fixture_echo.h"
#include <limits.h>
#include <stdio.h>
#include <stdlib.h>
typedef struct { int16_t total; int16_t count; } counter_state;
static uint32_t put(l400_service_output_v1 *o, int value) {
    char text[8]; int n=snprintf(text,sizeof(text),"%d",value);
    if (n<0 || (uint32_t)n>o->capacity) return L400_SERVICE_CAPACITY;
    memcpy(o->data,text,(size_t)n); o->length=(uint32_t)n; return 0;
}
uint32_t fixture_post_v1(void *raw, const l400_service_call_v1 *c) {
    counter_state *s=(counter_state*)raw; char text[8], *end; long delta;
    int total; uint32_t i;
    if (!fixture_post_matches(c) || s==NULL || c->result==NULL || c->inputs[0].length>6 || c->inputs[1].length!=8) return L400_SERVICE_ARGUMENT;
    memcpy(text,c->inputs[0].data,c->inputs[0].length); text[c->inputs[0].length]='\0';
    delta=strtol(text,&end,10);
    if (*end!='\0' || delta<INT16_MIN || delta>INT16_MAX) return L400_SERVICE_INPUT;
    total=(int)s->total+(int)delta;
    if (total<INT16_MIN || total>INT16_MAX || s->count==INT16_MAX) return L400_SERVICE_PROVIDER;
    s->total=(int16_t)total; s->count=(int16_t)(s->count+1);
    if (c->outputs[0].capacity<8) return L400_SERVICE_CAPACITY;
    for (i=0;i<8;i++) {uint8_t b=c->inputs[1].data[i]; c->outputs[0].data[i]=(uint8_t)((b>='a' && b<='z')?b-32:b);}
    c->outputs[0].length=8;
    if (put(&c->outputs[1],s->count)!=0) return L400_SERVICE_CAPACITY;
    return put(c->result,s->total);
}
uint32_t fixture_read_v1(void *raw, const l400_service_call_v1 *c) {
    counter_state *s=(counter_state*)raw;
    if (!fixture_read_matches(c) || s==NULL || c->result==NULL) return L400_SERVICE_ARGUMENT;
    return put(c->result,s->total);
}
uint32_t fixture_bad_metadata(void *raw, const l400_service_call_v1 *c) {
    uint32_t rc=fixture_post_v1(raw,c); if (rc!=0) return rc;
    /* Modify only an owned descriptor, never follow or dereference this NULL. */
    c->outputs[0].data=NULL; return 0;
}
uint32_t fixture_bad_return(void *raw, const l400_service_call_v1 *c) {
    uint32_t rc=fixture_post_v1(raw,c); if (rc!=0) return rc;
    c->result->data[0]='+'; c->result->data[1]='1'; c->result->length=2; return 0;
}
uint32_t fixture_error_after_effect(void *raw, const l400_service_call_v1 *c) {
    uint32_t rc=fixture_post_v1(raw,c); return rc==0?73:rc;
}
uint32_t fixture_c_consumer(const l400_service_host_v1 *post, const l400_service_host_v1 *read) {
    uint8_t note[8]={'f','i','r','s','t',' ',' ',' '}, receipt[6], result[6];
    l400_service_input_v1 in[2]={{0,(const uint8_t*)"2",1},{1,note,8}};
    l400_service_output_v1 out[2]={{1,note,8,77},{2,receipt,6,88}}, ret={UINT32_MAX,result,6,99};
    uint32_t rc;
    memset(receipt,'#',sizeof(receipt)); memset(result,'?',sizeof(result));
    rc=fixture_post_invoke(post,in,out,&ret);
    if (rc!=0 || memcmp(note,"FIRST   ",8)!=0 || out[0].length!=8 || out[1].length!=1 || receipt[0]!='1' || receipt[1]!='#' || ret.length!=1 || result[0]!='2' || result[1]!='?') return 101;
    in[0].data=(const uint8_t*)"3";
    rc=fixture_post_invoke(post,in,out,&ret);
    if (rc!=0 || out[1].length!=1 || receipt[0]!='2' || ret.length!=1 || result[0]!='5') return 102;
    rc=fixture_read_invoke(read,NULL,NULL,&ret);
    if (rc!=0 || ret.length!=1 || result[0]!='5') return 103;
    return 0;
}

uint32_t fixture_echo_v1(void *raw, const l400_service_call_v1 *c) {
    counter_state *s=(counter_state*)raw;
    if (!fixture_echo_matches(c) || s==NULL || c->result==NULL || c->outputs[0].capacity<c->inputs[1].length || c->outputs[1].capacity<3 || c->result->capacity<c->inputs[0].length) return L400_SERVICE_ARGUMENT;
    if (s->count==INT16_MAX) return L400_SERVICE_PROVIDER;
    memcpy(c->outputs[0].data,c->inputs[1].data,c->inputs[1].length);c->outputs[0].length=c->inputs[1].length;
    memcpy(c->outputs[1].data,"OK ",3);c->outputs[1].length=3;
    memcpy(c->result->data,c->inputs[0].data,c->inputs[0].length);c->result->length=c->inputs[0].length;
    s->count=(int16_t)(s->count+1);return 0;
}
uint32_t fixture_echo_consumer(const l400_service_host_v1 *host) {
    static const uint8_t exact[]="9007199254740992.03";
    uint8_t flag[4]={'*','O','N','#'}, note[3], result[34];
    l400_service_input_v1 in[2]={{0,exact,sizeof(exact)-1u},{1,flag,3}};
    l400_service_output_v1 out[2]={{1,flag,4,77},{2,note,3,88}}, ret={UINT32_MAX,result,34,99};
    uint32_t rc;memset(note,'#',sizeof(note));memset(result,'#',sizeof(result));
    rc=fixture_echo_invoke(host,in,out,&ret);
    if (rc!=0 || out[0].length!=3 || memcmp(flag,"*ON#",4)!=0 || out[1].length!=3 || memcmp(note,"OK ",3)!=0 || ret.length!=sizeof(exact)-1u || memcmp(result,exact,sizeof(exact)-1u)!=0 || result[sizeof(exact)-1u]!='#') return 104;
    return 0;
}
