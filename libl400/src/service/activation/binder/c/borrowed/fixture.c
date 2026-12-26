/* Own reviewed synchronous C11 producer and consumer; no loader or main. */
#include "root.h"
#include "leaf.h"
#include "count.h"
#include "import.h"
#include <stdio.h>
#include <limits.h>
typedef struct { int16_t total, entries; } own_state;
static uint32_t put(l400_service_output_v1 *o,const uint8_t *v,uint32_t n) {
 if(o==NULL || n>o->capacity)return L400_SERVICE_CAPACITY;
 memcpy(o->data,v,n);o->length=n;return 0;
}
static uint32_t integer(l400_service_output_v1 *o,int16_t value) {
 char text[7];int n=snprintf(text,sizeof(text),"%d",(int)value);
 if(n<1 || n>6)return L400_SERVICE_PROVIDER;
 return put(o,(const uint8_t *)text,(uint32_t)n);
}
static uint32_t leaf_body(void *state,const l400_service_call_v1 *c,const l400_service_borrowed_host_v1 *h,int fail) {
 own_state *s=state;uint32_t rc,closed;char delta[7];int value,next;
 if(!own_leaf_matches(c) || h==NULL || h->abi_version!=L400_SERVICE_BORROWED_ABI)return L400_SERVICE_CONTRACT;
 rc=h->enter(h->context);if(rc!=0)return rc;
 rc=h->work(h->context,2);if(rc!=0)goto done;
 memcpy(delta,c->inputs[0].data,c->inputs[0].length);delta[c->inputs[0].length]=0;
 if(sscanf(delta,"%d",&value)!=1){rc=L400_SERVICE_INPUT;goto done;}
 next=(int)s->total+value;
 if(next<INT16_MIN || next>INT16_MAX || s->entries==INT16_MAX){rc=L400_SERVICE_PROVIDER;goto done;}
 s->total=(int16_t)next;s->entries++;
 if(fail){rc=L400_SERVICE_PROVIDER;goto done;}
 rc=put(&c->outputs[0],(const uint8_t *)"POSTED  ",8);if(rc!=0)goto done;
 rc=integer(&c->outputs[1],s->total);if(rc!=0)goto done;
 rc=put(&c->outputs[2],(const uint8_t *)(c->inputs[2].length==3?"*OFF":"*ON"),c->inputs[2].length==3?4u:3u);if(rc!=0)goto done;
 rc=put(c->result,c->inputs[3].data,c->inputs[3].length);
 done:closed=h->leave(h->context);return rc!=0?rc:closed;
}
uint32_t borrowed_leaf_v1(void *s,const l400_service_call_v1 *c,const l400_service_borrowed_host_v1 *h) {return leaf_body(s,c,h,0);}
uint32_t borrowed_leaf_error(void *s,const l400_service_call_v1 *c,const l400_service_borrowed_host_v1 *h) {return leaf_body(s,c,h,1);}
uint32_t borrowed_count_v1(void *state,const l400_service_call_v1 *c,const l400_service_borrowed_host_v1 *h) {
 own_state *s=state;uint32_t rc,closed;
 if(!own_count_matches(c))return L400_SERVICE_CONTRACT;
 rc=h->enter(h->context);if(rc!=0)return rc;
 rc=h->work(h->context,1);if(rc==0)rc=integer(c->result,s->entries);
 closed=h->leave(h->context);return rc!=0?rc:closed;
}
static uint32_t root_body(void *state,const l400_service_call_v1 *c,const l400_service_borrowed_host_v1 *h,int bad) {
 own_state *s=state;uint32_t rc,closed;unsigned i;
 uint8_t note[8],receipt[6],flag[4],result[33];
 l400_service_input_v1 in[4];
 l400_service_output_v1 out[3]={{1,note,8,77},{2,receipt,6,88},{3,flag,4,99}};
 l400_service_output_v1 returned={UINT32_MAX,result,33,111};
 if(!own_root_matches(c))return L400_SERVICE_CONTRACT;
 rc=h->enter(h->context);if(rc!=0)return rc;
 rc=h->work(h->context,1);if(rc!=0)goto done;
 if(s->entries==INT16_MAX){rc=L400_SERVICE_PROVIDER;goto done;}s->entries++;
 memset(note,165,sizeof(note));memset(receipt,165,sizeof(receipt));memset(flag,165,sizeof(flag));memset(result,165,sizeof(result));
 memcpy(in,c->inputs,sizeof(in));
 if(bad==1)out[1].capacity=1;
 if(bad==2)out[1].data=note+1;
 for(i=0;i<2;i++) {
  rc=h->work(h->context,1);if(rc!=0)goto done;
  if(bad==3 && i==0) {memcpy(note,"ADD",3);rc=own_import_invoke(h,note,3,in,out,&returned);}
  else rc=own_import_import(h,in,out,&returned);
  if(rc!=0) {
   /* A failed child acceptance must not modify ANY caller byte or length. */
   if(i==0) {
    unsigned j;for(j=0;j<8;j++)if(note[j]!=165){rc=L400_SERVICE_INTERNAL;goto done;}
    for(j=0;j<6;j++)if(receipt[j]!=165){rc=L400_SERVICE_INTERNAL;goto done;}
    for(j=0;j<4;j++)if(flag[j]!=165){rc=L400_SERVICE_INTERNAL;goto done;}
    for(j=0;j<33;j++)if(result[j]!=165){rc=L400_SERVICE_INTERNAL;goto done;}
    if(out[0].length!=77 || out[1].length!=88 || out[2].length!=99 || returned.length!=111){rc=L400_SERVICE_INTERNAL;goto done;}
   }
   goto done;
  }
  in[1].data=note;in[1].length=out[0].length;in[2].data=flag;in[2].length=out[2].length;
 }
 for(i=0;i<3;i++){rc=put(&c->outputs[i],out[i].data,out[i].length);if(rc!=0)goto done;}
 rc=put(c->result,returned.data,returned.length);
 done:closed=h->leave(h->context);return rc!=0?rc:closed;
}
uint32_t borrowed_root_v1(void *s,const l400_service_call_v1 *c,const l400_service_borrowed_host_v1 *h) {return root_body(s,c,h,0);}
uint32_t borrowed_root_capacity(void *s,const l400_service_call_v1 *c,const l400_service_borrowed_host_v1 *h) {return root_body(s,c,h,1);}
uint32_t borrowed_root_overlap(void *s,const l400_service_call_v1 *c,const l400_service_borrowed_host_v1 *h) {return root_body(s,c,h,2);}
uint32_t borrowed_root_bad_metadata(void *s,const l400_service_call_v1 *c,const l400_service_borrowed_host_v1 *h) {
 uint32_t rc=root_body(s,c,h,0);if(rc==0)c->outputs[0].capacity++;return rc;
}
uint32_t borrowed_root_bad_return(void *s,const l400_service_call_v1 *c,const l400_service_borrowed_host_v1 *h) {
 uint32_t rc=root_body(s,c,h,0);if(rc==0)rc=put(c->result,(const uint8_t *)"1e3",3);return rc;
}
static uint32_t caught(void *s,const l400_service_call_v1 *c,const l400_service_borrowed_host_v1 *h,int bad) {
 own_state *state=s;uint32_t rc;
 if(!own_root_matches(c))return L400_SERVICE_CONTRACT;
 state->entries++;
 if(bad==0)rc=h->work(h->context,UINT64_MAX);
 else if(bad==1)rc=h->leave(h->context);
 else rc=h->invoke(h->context,(const uint8_t *)"UNDECLARED",10,c);
 if(rc!=L400_SERVICE_BORROWED_REJECTED)return L400_SERVICE_INTERNAL;
 rc=put(&c->outputs[0],(const uint8_t *)"CAUGHT  ",8);if(rc!=0)return rc;
 rc=integer(&c->outputs[1],99);if(rc!=0)return rc;
 rc=put(&c->outputs[2],(const uint8_t *)"*ON",3);if(rc!=0)return rc;
 return put(c->result,c->inputs[3].data,c->inputs[3].length);
}
uint32_t borrowed_root_caught_work(void *s,const l400_service_call_v1 *c,const l400_service_borrowed_host_v1 *h) {return caught(s,c,h,0);}
uint32_t borrowed_root_caught_scope(void *s,const l400_service_call_v1 *c,const l400_service_borrowed_host_v1 *h) {return caught(s,c,h,1);}
uint32_t borrowed_root_caught_alias(void *s,const l400_service_call_v1 *c,const l400_service_borrowed_host_v1 *h) {return caught(s,c,h,2);}
uint32_t borrowed_root_leaked_scope(void *s,const l400_service_call_v1 *c,const l400_service_borrowed_host_v1 *h) {
 uint32_t rc=h->enter(h->context);if(rc!=0)return rc;return root_body(s,c,h,0);
}

uint32_t borrowed_root_wrong_signature(void *s,const l400_service_call_v1 *c,const l400_service_borrowed_host_v1 *h) {
 (void)s;return h->invoke(h->context,(const uint8_t *)"ADD",3,c);
}
uint32_t borrowed_root_wrong_abi(void *s,const l400_service_call_v1 *c,const l400_service_borrowed_host_v1 *h) {
 l400_service_call_v1 child=*c;(void)s;
 child.signature=own_import_signature;child.signature_length=(uint32_t)sizeof(own_import_signature)-1u;child.abi_version=1;
 return h->invoke(h->context,(const uint8_t *)"ADD",3,&child);
}

uint32_t borrowed_root_alias_buffer(void *s,const l400_service_call_v1 *c,const l400_service_borrowed_host_v1 *h) {return root_body(s,c,h,3);}
