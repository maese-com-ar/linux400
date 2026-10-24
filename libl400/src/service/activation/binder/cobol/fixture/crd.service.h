/* Generated formal service binding; same-host C ABI1, not IBM ABI. */
#ifndef L400_SERVICE_CRD_SVC_df188ebf9110235a_H
#define L400_SERVICE_CRD_SVC_df188ebf9110235a_H
#ifdef CRD_SVC_SERVICE_BINDING_DEFINED
#error "Prefix reused for a different service export"
#endif
#define CRD_SVC_SERVICE_BINDING_DEFINED 1
#include <string.h>
#include "l400_service_v1.h"
static const uint8_t crd_svc_signature[] = "L400EXPORT1|{\"name\":\"READ\",\"native_symbol\":\"cob_read_v1\",\"semantic_version\":1,\"parameters\":[],\"result\":{\"kind\":\"decimal\",\"precision\":31,\"scale\":2},\"context\":\"none\"}";
enum { CRD_SVC_INPUT_COUNT=0, CRD_SVC_OUTPUT_COUNT=0, CRD_SVC_HAS_RESULT=1 };
static inline int crd_svc_matches(const l400_service_call_v1 *c) {
    return c != NULL && c->abi_version == 1 && c->signature != NULL && c->signature_length == sizeof(crd_svc_signature)-1u && c->input_count == CRD_SVC_INPUT_COUNT && c->output_count == CRD_SVC_OUTPUT_COUNT && memcmp(c->signature,crd_svc_signature,sizeof(crd_svc_signature)-1u)==0;
}
static inline uint32_t crd_svc_invoke(const l400_service_host_v1 *h, const l400_service_input_v1 *in, l400_service_output_v1 *out, l400_service_output_v1 *result) {
    l400_service_call_v1 c;
    if (h==NULL || h->abi_version!=1 || h->invoke==NULL) return L400_SERVICE_ARGUMENT;
    c.abi_version=1; c.signature=crd_svc_signature; c.signature_length=(uint32_t)sizeof(crd_svc_signature)-1u; c.inputs=in; c.input_count=CRD_SVC_INPUT_COUNT; c.outputs=out; c.output_count=CRD_SVC_OUTPUT_COUNT; c.result=result;
    return h->invoke(h->context,&c);
}
#ifdef __cplusplus
extern "C" {
#endif
uint32_t cob_read_v1(void *state, const l400_service_call_v1 *call);
#ifdef __cplusplus
}
#endif
#endif
