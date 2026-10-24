/* Generated formal service binding; same-host C ABI1, not IBM ABI. */
#ifndef L400_SERVICE_CPST_SVC_342e420ed400d0ea_H
#define L400_SERVICE_CPST_SVC_342e420ed400d0ea_H
#ifdef CPST_SVC_SERVICE_BINDING_DEFINED
#error "Prefix reused for a different service export"
#endif
#define CPST_SVC_SERVICE_BINDING_DEFINED 1
#include <string.h>
#include "l400_service_v1.h"
static const uint8_t cpst_svc_signature[] = "L400EXPORT1|{\"name\":\"POST\",\"native_symbol\":\"cob_post_v1\",\"semantic_version\":1,\"parameters\":[{\"name\":\"DELTA\",\"mode\":\"value\",\"scalar\":{\"kind\":\"decimal\",\"precision\":31,\"scale\":2}},{\"name\":\"NOTE\",\"mode\":\"copy_in_out\",\"scalar\":{\"kind\":\"character\",\"length\":8}},{\"name\":\"COUNT\",\"mode\":\"copy_out\",\"scalar\":{\"kind\":\"int16\"}},{\"name\":\"LOCAL\",\"mode\":\"copy_out\",\"scalar\":{\"kind\":\"int16\"}}],\"result\":{\"kind\":\"decimal\",\"precision\":31,\"scale\":2},\"context\":\"none\"}";
enum { CPST_SVC_INPUT_COUNT=2, CPST_SVC_OUTPUT_COUNT=3, CPST_SVC_HAS_RESULT=1 };
static inline int cpst_svc_matches(const l400_service_call_v1 *c) {
    return c != NULL && c->abi_version == 1 && c->signature != NULL && c->signature_length == sizeof(cpst_svc_signature)-1u && c->input_count == CPST_SVC_INPUT_COUNT && c->output_count == CPST_SVC_OUTPUT_COUNT && memcmp(c->signature,cpst_svc_signature,sizeof(cpst_svc_signature)-1u)==0;
}
static inline uint32_t cpst_svc_invoke(const l400_service_host_v1 *h, const l400_service_input_v1 *in, l400_service_output_v1 *out, l400_service_output_v1 *result) {
    l400_service_call_v1 c;
    if (h==NULL || h->abi_version!=1 || h->invoke==NULL) return L400_SERVICE_ARGUMENT;
    c.abi_version=1; c.signature=cpst_svc_signature; c.signature_length=(uint32_t)sizeof(cpst_svc_signature)-1u; c.inputs=in; c.input_count=CPST_SVC_INPUT_COUNT; c.outputs=out; c.output_count=CPST_SVC_OUTPUT_COUNT; c.result=result;
    return h->invoke(h->context,&c);
}
#ifdef __cplusplus
extern "C" {
#endif
uint32_t cob_post_v1(void *state, const l400_service_call_v1 *call);
#ifdef __cplusplus
}
#endif
#endif
