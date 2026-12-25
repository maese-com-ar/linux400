/* Generated own borrowed service binding: C ABI2, not IBM ABI. */
#ifndef L400_SERVICE_BORROWED_OWN_IMPORT_909814073f22b98e_H
#define L400_SERVICE_BORROWED_OWN_IMPORT_909814073f22b98e_H
#ifdef OWN_IMPORT_BORROWED_BINDING_DEFINED
#error "Prefix reused for a different borrowed export/import"
#endif
#define OWN_IMPORT_BORROWED_BINDING_DEFINED 1
#include <string.h>
#include "l400_service_borrowed_v1.h"
static const uint8_t own_import_signature[] = "L400EXPORT1|{\"name\":\"ADD\",\"native_symbol\":\"borrowed_leaf_v1\",\"semantic_version\":1,\"parameters\":[{\"name\":\"DELTA\",\"mode\":\"value\",\"scalar\":{\"kind\":\"int16\"}},{\"name\":\"NOTE\",\"mode\":\"copy_in_out\",\"scalar\":{\"kind\":\"character\",\"length\":8}},{\"name\":\"RECEIPT\",\"mode\":\"copy_out\",\"scalar\":{\"kind\":\"int16\"}},{\"name\":\"FLAG\",\"mode\":\"copy_in_out\",\"scalar\":{\"kind\":\"indicator\"}},{\"name\":\"EXACT\",\"mode\":\"value\",\"scalar\":{\"kind\":\"decimal\",\"precision\":31,\"scale\":2}}],\"result\":{\"kind\":\"decimal\",\"precision\":31,\"scale\":2},\"context\":\"borrowed-imports-v1\"}";
enum { OWN_IMPORT_INPUT_COUNT=4, OWN_IMPORT_OUTPUT_COUNT=3, OWN_IMPORT_HAS_RESULT=1 };
static inline int own_import_matches(const l400_service_call_v1 *c) {
 return c!=NULL && c->abi_version==L400_SERVICE_BORROWED_ABI && c->signature!=NULL && c->signature_length==sizeof(own_import_signature)-1u && c->input_count==OWN_IMPORT_INPUT_COUNT && c->output_count==OWN_IMPORT_OUTPUT_COUNT && memcmp(c->signature,own_import_signature,sizeof(own_import_signature)-1u)==0;
}
static inline uint32_t own_import_invoke(const l400_service_borrowed_host_v1 *h,const uint8_t *alias,uint32_t alias_length,const l400_service_input_v1 *in,l400_service_output_v1 *out,l400_service_output_v1 *result) {
 l400_service_call_v1 c;uint32_t rc,closed;
 if(h==NULL || h->abi_version!=L400_SERVICE_BORROWED_ABI || h->invoke==NULL || h->enter==NULL || h->leave==NULL) return L400_SERVICE_ARGUMENT;
 c.abi_version=L400_SERVICE_BORROWED_ABI;c.signature=own_import_signature;c.signature_length=(uint32_t)sizeof(own_import_signature)-1u;c.inputs=in;c.input_count=OWN_IMPORT_INPUT_COUNT;c.outputs=out;c.output_count=OWN_IMPORT_OUTPUT_COUNT;c.result=result;
 rc=h->enter(h->context);if(rc!=0)return rc;
 rc=h->invoke(h->context,alias,alias_length,&c);closed=h->leave(h->context);
 return rc!=0 ? rc : closed;
}
#ifdef __cplusplus
extern "C" {
#endif
uint32_t borrowed_leaf_v1(void *,const l400_service_call_v1 *,const l400_service_borrowed_host_v1 *);
#ifdef __cplusplus
}
#endif
static inline uint32_t own_import_import(const l400_service_borrowed_host_v1 *h,const l400_service_input_v1 *in,l400_service_output_v1 *out,l400_service_output_v1 *result) {
 static const uint8_t alias[]="ADD";
 return own_import_invoke(h,alias,(uint32_t)sizeof(alias)-1u,in,out,result);
}
#endif
