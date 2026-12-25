/* Generated formal service binding; same-host C ABI1, not IBM ABI. */
#ifndef L400_SERVICE_FIXTURE_POST_e86924b9632af071_H
#define L400_SERVICE_FIXTURE_POST_e86924b9632af071_H
#ifdef FIXTURE_POST_SERVICE_BINDING_DEFINED
#error "Prefix reused for a different service export"
#endif
#define FIXTURE_POST_SERVICE_BINDING_DEFINED 1
#include <string.h>
#include "l400_service_v1.h"
static const uint8_t fixture_post_signature[] = "L400EXPORT1|{\"name\":\"POST\",\"native_symbol\":\"fixture_post_v1\",\"semantic_version\":1,\"parameters\":[{\"name\":\"DELTA\",\"mode\":\"value\",\"scalar\":{\"kind\":\"int16\"}},{\"name\":\"NOTE\",\"mode\":\"copy_in_out\",\"scalar\":{\"kind\":\"character\",\"length\":8}},{\"name\":\"RECEIPT\",\"mode\":\"copy_out\",\"scalar\":{\"kind\":\"int16\"}}],\"result\":{\"kind\":\"int16\"},\"context\":\"none\"}";
enum { FIXTURE_POST_INPUT_COUNT=2, FIXTURE_POST_OUTPUT_COUNT=2, FIXTURE_POST_HAS_RESULT=1 };
static inline int fixture_post_matches(const l400_service_call_v1 *c) {
    return c != NULL && c->abi_version == 1 && c->signature != NULL && c->signature_length == sizeof(fixture_post_signature)-1u && c->input_count == FIXTURE_POST_INPUT_COUNT && c->output_count == FIXTURE_POST_OUTPUT_COUNT && memcmp(c->signature,fixture_post_signature,sizeof(fixture_post_signature)-1u)==0;
}
static inline uint32_t fixture_post_invoke(const l400_service_host_v1 *h, const l400_service_input_v1 *in, l400_service_output_v1 *out, l400_service_output_v1 *result) {
    l400_service_call_v1 c;
    if (h==NULL || h->abi_version!=1 || h->invoke==NULL) return L400_SERVICE_ARGUMENT;
    c.abi_version=1; c.signature=fixture_post_signature; c.signature_length=(uint32_t)sizeof(fixture_post_signature)-1u; c.inputs=in; c.input_count=FIXTURE_POST_INPUT_COUNT; c.outputs=out; c.output_count=FIXTURE_POST_OUTPUT_COUNT; c.result=result;
    return h->invoke(h->context,&c);
}
#ifdef __cplusplus
extern "C" {
#endif
uint32_t fixture_post_v1(void *state, const l400_service_call_v1 *call);
#ifdef __cplusplus
}
#endif
#endif
