/* Generated own resource binding: C ABI3, not IBM/ILE ABI. */
#ifndef L400_SERVICE_RESOURCES_OWN_STEP_05e17648e0562c16_H
#define L400_SERVICE_RESOURCES_OWN_STEP_05e17648e0562c16_H
#ifdef OWN_STEP_RESOURCES_BINDING_DEFINED
#error "Prefix reused for a different resource export/import"
#endif
#define OWN_STEP_RESOURCES_BINDING_DEFINED 1
#include <string.h>
#include "l400_service_resources_v1.h"
static const uint8_t own_step_signature[]="L400EXPORT1|{\"name\":\"STEP\",\"native_symbol\":\"own_c_resource_step_v1\",\"semantic_version\":1,\"parameters\":[{\"name\":\"MODE\",\"mode\":\"value\",\"scalar\":{\"kind\":\"int16\"}},{\"name\":\"AMOUNT\",\"mode\":\"copy_out\",\"scalar\":{\"kind\":\"decimal\",\"precision\":18,\"scale\":2}}],\"result\":{\"kind\":\"int16\"},\"context\":\"borrowed-resources-v1\"}";
enum { OWN_STEP_INPUT_COUNT=1, OWN_STEP_OUTPUT_COUNT=1, OWN_STEP_HAS_RESULT=1 };
static inline int own_step_matches(const l400_service_call_v1 *c) {
 return c!=NULL && c->abi_version==L400_SERVICE_RESOURCES_ABI && c->signature!=NULL && c->signature_length==sizeof(own_step_signature)-1u && c->input_count==OWN_STEP_INPUT_COUNT && c->output_count==OWN_STEP_OUTPUT_COUNT && memcmp(c->signature,own_step_signature,sizeof(own_step_signature)-1u)==0;
}
static inline uint32_t own_step_invoke(const l400_service_resources_host_v1 *h,const uint8_t *alias,uint32_t alias_length,const l400_service_input_v1 *in,l400_service_output_v1 *out,l400_service_output_v1 *result) {
 l400_service_call_v1 c;uint32_t rc,closed;
 if(h==NULL || h->abi_version!=L400_SERVICE_RESOURCES_ABI || h->invoke==NULL || h->enter==NULL || h->leave==NULL) return L400_SERVICE_ARGUMENT;
 c.abi_version=L400_SERVICE_RESOURCES_ABI;c.signature=own_step_signature;c.signature_length=(uint32_t)sizeof(own_step_signature)-1u;c.inputs=in;c.input_count=OWN_STEP_INPUT_COUNT;c.outputs=out;c.output_count=OWN_STEP_OUTPUT_COUNT;c.result=result;
 rc=h->enter(h->context);if(rc!=0)return rc;
 rc=h->invoke(h->context,alias,alias_length,&c);closed=h->leave(h->context);
 return rc!=0?rc:closed;
}
#ifdef __cplusplus
extern "C" {
#endif
uint32_t own_c_resource_step_v1(void *,const l400_service_call_v1 *,const l400_service_resources_host_v1 *);
#ifdef __cplusplus
}
#endif
static inline uint32_t own_step_import(const l400_service_resources_host_v1 *h,const l400_service_input_v1 *in,l400_service_output_v1 *out,l400_service_output_v1 *result) {
 static const uint8_t alias[]="STEP";return own_step_invoke(h,alias,(uint32_t)sizeof(alias)-1u,in,out,result);
}
#endif
