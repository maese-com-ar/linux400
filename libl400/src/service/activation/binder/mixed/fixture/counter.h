/* Generated own borrowed service binding: C ABI2, not IBM ABI. */
#ifndef L400_SERVICE_BORROWED_MIXED_COUNTER_74a8a5a30254843d_H
#define L400_SERVICE_BORROWED_MIXED_COUNTER_74a8a5a30254843d_H
#ifdef MIXED_COUNTER_BORROWED_BINDING_DEFINED
#error "Prefix reused for a different borrowed export/import"
#endif
#define MIXED_COUNTER_BORROWED_BINDING_DEFINED 1
#include <string.h>
#include "l400_service_borrowed_v1.h"
static const uint8_t mixed_counter_signature[] = "L400EXPORT1|{\"name\":\"COUNTER\",\"native_symbol\":\"mixed_c_counter_v1\",\"semantic_version\":1,\"parameters\":[],\"result\":{\"kind\":\"int16\"},\"context\":\"borrowed-imports-v1\"}";
enum { MIXED_COUNTER_INPUT_COUNT=0, MIXED_COUNTER_OUTPUT_COUNT=0, MIXED_COUNTER_HAS_RESULT=1 };
static inline int mixed_counter_matches(const l400_service_call_v1 *c) {
 return c!=NULL && c->abi_version==L400_SERVICE_BORROWED_ABI && c->signature!=NULL && c->signature_length==sizeof(mixed_counter_signature)-1u && c->input_count==MIXED_COUNTER_INPUT_COUNT && c->output_count==MIXED_COUNTER_OUTPUT_COUNT && memcmp(c->signature,mixed_counter_signature,sizeof(mixed_counter_signature)-1u)==0;
}
static inline uint32_t mixed_counter_invoke(const l400_service_borrowed_host_v1 *h,const uint8_t *alias,uint32_t alias_length,const l400_service_input_v1 *in,l400_service_output_v1 *out,l400_service_output_v1 *result) {
 l400_service_call_v1 c;uint32_t rc,closed;
 if(h==NULL || h->abi_version!=L400_SERVICE_BORROWED_ABI || h->invoke==NULL || h->enter==NULL || h->leave==NULL) return L400_SERVICE_ARGUMENT;
 c.abi_version=L400_SERVICE_BORROWED_ABI;c.signature=mixed_counter_signature;c.signature_length=(uint32_t)sizeof(mixed_counter_signature)-1u;c.inputs=in;c.input_count=MIXED_COUNTER_INPUT_COUNT;c.outputs=out;c.output_count=MIXED_COUNTER_OUTPUT_COUNT;c.result=result;
 rc=h->enter(h->context);if(rc!=0)return rc;
 rc=h->invoke(h->context,alias,alias_length,&c);closed=h->leave(h->context);
 return rc!=0 ? rc : closed;
}
#ifdef __cplusplus
extern "C" {
#endif
uint32_t mixed_c_counter_v1(void *,const l400_service_call_v1 *,const l400_service_borrowed_host_v1 *);
#ifdef __cplusplus
}
#endif
#endif
