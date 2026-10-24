/* Generated formal service binding; same-host C ABI1, not IBM ABI. */
#ifndef L400_SERVICE_RPG_POST_e5659a08904ee87e_H
#define L400_SERVICE_RPG_POST_e5659a08904ee87e_H
#ifdef RPG_POST_SERVICE_BINDING_DEFINED
#error "Prefix reused for a different service export"
#endif
#define RPG_POST_SERVICE_BINDING_DEFINED 1
#include <string.h>
#include "l400_service_v1.h"
static const uint8_t rpg_post_signature[] = "L400EXPORT1|{\"name\":\"POST\",\"native_symbol\":\"rpg_post_v1\",\"semantic_version\":1,\"parameters\":[{\"name\":\"DELTA\",\"mode\":\"value\",\"scalar\":{\"kind\":\"decimal\",\"precision\":31,\"scale\":2}},{\"name\":\"NOTE\",\"mode\":\"copy_in_out\",\"scalar\":{\"kind\":\"character\",\"length\":8}},{\"name\":\"RECEIPT\",\"mode\":\"copy_in_out\",\"scalar\":{\"kind\":\"int16\"}},{\"name\":\"FLAG\",\"mode\":\"copy_in_out\",\"scalar\":{\"kind\":\"indicator\"}},{\"name\":\"POLICY\",\"mode\":\"value\",\"scalar\":{\"kind\":\"int16\"}}],\"result\":{\"kind\":\"decimal\",\"precision\":31,\"scale\":2},\"context\":\"none\"}";
enum { RPG_POST_INPUT_COUNT=5, RPG_POST_OUTPUT_COUNT=3, RPG_POST_HAS_RESULT=1 };
static inline int rpg_post_matches(const l400_service_call_v1 *c) {
    return c != NULL && c->abi_version == 1 && c->signature != NULL && c->signature_length == sizeof(rpg_post_signature)-1u && c->input_count == RPG_POST_INPUT_COUNT && c->output_count == RPG_POST_OUTPUT_COUNT && memcmp(c->signature,rpg_post_signature,sizeof(rpg_post_signature)-1u)==0;
}
static inline uint32_t rpg_post_invoke(const l400_service_host_v1 *h, const l400_service_input_v1 *in, l400_service_output_v1 *out, l400_service_output_v1 *result) {
    l400_service_call_v1 c;
    if (h==NULL || h->abi_version!=1 || h->invoke==NULL) return L400_SERVICE_ARGUMENT;
    c.abi_version=1; c.signature=rpg_post_signature; c.signature_length=(uint32_t)sizeof(rpg_post_signature)-1u; c.inputs=in; c.input_count=RPG_POST_INPUT_COUNT; c.outputs=out; c.output_count=RPG_POST_OUTPUT_COUNT; c.result=result;
    return h->invoke(h->context,&c);
}
#ifdef __cplusplus
extern "C" {
#endif
uint32_t rpg_post_v1(void *state, const l400_service_call_v1 *call);
#ifdef __cplusplus
}
#endif
#endif
