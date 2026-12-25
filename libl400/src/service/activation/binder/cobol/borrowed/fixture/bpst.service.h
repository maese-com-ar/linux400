/* Generated own borrowed service binding: C ABI2, not IBM ABI. */
#ifndef L400_SERVICE_BORROWED_BPST_SVC_f742b8c90e0fe5d2_H
#define L400_SERVICE_BORROWED_BPST_SVC_f742b8c90e0fe5d2_H
#ifdef BPST_SVC_BORROWED_BINDING_DEFINED
#error "Prefix reused for a different borrowed export/import"
#endif
#define BPST_SVC_BORROWED_BINDING_DEFINED 1
#include <string.h>
#include "l400_service_borrowed_v1.h"
#include "l400_service_cobol_borrowed_v1.h"
static const uint8_t bpst_svc_signature[] = "L400EXPORT1|{\"name\":\"POST\",\"native_symbol\":\"borrowed_cob_post_v1\",\"semantic_version\":1,\"parameters\":[{\"name\":\"DELTA\",\"mode\":\"value\",\"scalar\":{\"kind\":\"decimal\",\"precision\":31,\"scale\":2}},{\"name\":\"NOTE\",\"mode\":\"copy_in_out\",\"scalar\":{\"kind\":\"character\",\"length\":8}},{\"name\":\"COUNT\",\"mode\":\"copy_out\",\"scalar\":{\"kind\":\"int16\"}},{\"name\":\"LOCAL\",\"mode\":\"copy_out\",\"scalar\":{\"kind\":\"int16\"}}],\"result\":{\"kind\":\"decimal\",\"precision\":31,\"scale\":2},\"context\":\"borrowed-imports-v1\"}";
enum { BPST_SVC_INPUT_COUNT=2, BPST_SVC_OUTPUT_COUNT=3, BPST_SVC_HAS_RESULT=1 };
static inline int bpst_svc_matches(const l400_service_call_v1 *c) {
 return c!=NULL && c->abi_version==L400_SERVICE_BORROWED_ABI && c->signature!=NULL && c->signature_length==sizeof(bpst_svc_signature)-1u && c->input_count==BPST_SVC_INPUT_COUNT && c->output_count==BPST_SVC_OUTPUT_COUNT && memcmp(c->signature,bpst_svc_signature,sizeof(bpst_svc_signature)-1u)==0;
}
#ifdef __cplusplus
extern "C" {
#endif
uint32_t borrowed_cob_post_v1(void *,const l400_service_call_v1 *,const l400_service_cobol_borrowed_host_v1 *);
#ifdef __cplusplus
}
#endif
#endif
