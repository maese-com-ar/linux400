/* Generated formal service binding; same-host C ABI1, not IBM ABI. */
#ifndef L400_SERVICE_FIXTURE_ECHO_384d7c46e75fa6af_H
#define L400_SERVICE_FIXTURE_ECHO_384d7c46e75fa6af_H
#ifdef FIXTURE_ECHO_SERVICE_BINDING_DEFINED
#error "Prefix reused for a different service export"
#endif
#define FIXTURE_ECHO_SERVICE_BINDING_DEFINED 1
#include <string.h>
#include "l400_service_v1.h"
static const uint8_t fixture_echo_signature[] = "L400EXPORT1|{\"name\":\"ECHO\",\"native_symbol\":\"fixture_echo_v1\",\"semantic_version\":1,\"parameters\":[{\"name\":\"EXACT\",\"mode\":\"value\",\"scalar\":{\"kind\":\"decimal\",\"precision\":31,\"scale\":2}},{\"name\":\"FLAG\",\"mode\":\"copy_in_out\",\"scalar\":{\"kind\":\"indicator\"}},{\"name\":\"NOTE\",\"mode\":\"copy_out\",\"scalar\":{\"kind\":\"character\",\"length\":3}}],\"result\":{\"kind\":\"decimal\",\"precision\":31,\"scale\":2},\"context\":\"none\"}";
enum { FIXTURE_ECHO_INPUT_COUNT=2, FIXTURE_ECHO_OUTPUT_COUNT=2, FIXTURE_ECHO_HAS_RESULT=1 };
static inline int fixture_echo_matches(const l400_service_call_v1 *c) {
    return c != NULL && c->abi_version == 1 && c->signature != NULL && c->signature_length == sizeof(fixture_echo_signature)-1u && c->input_count == FIXTURE_ECHO_INPUT_COUNT && c->output_count == FIXTURE_ECHO_OUTPUT_COUNT && memcmp(c->signature,fixture_echo_signature,sizeof(fixture_echo_signature)-1u)==0;
}
static inline uint32_t fixture_echo_invoke(const l400_service_host_v1 *h, const l400_service_input_v1 *in, l400_service_output_v1 *out, l400_service_output_v1 *result) {
    l400_service_call_v1 c;
    if (h==NULL || h->abi_version!=1 || h->invoke==NULL) return L400_SERVICE_ARGUMENT;
    c.abi_version=1; c.signature=fixture_echo_signature; c.signature_length=(uint32_t)sizeof(fixture_echo_signature)-1u; c.inputs=in; c.input_count=FIXTURE_ECHO_INPUT_COUNT; c.outputs=out; c.output_count=FIXTURE_ECHO_OUTPUT_COUNT; c.result=result;
    return h->invoke(h->context,&c);
}
#ifdef __cplusplus
extern "C" {
#endif
uint32_t fixture_echo_v1(void *state, const l400_service_call_v1 *call);
#ifdef __cplusplus
}
#endif
#endif
