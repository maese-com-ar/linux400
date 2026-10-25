/* Generated own borrowed service binding: C ABI2, not IBM ABI. */
#ifndef L400_SERVICE_BORROWED_BRUN_SVC_badb713584f58d6e_H
#define L400_SERVICE_BORROWED_BRUN_SVC_badb713584f58d6e_H
#ifdef BRUN_SVC_BORROWED_BINDING_DEFINED
#error "Prefix reused for a different borrowed export/import"
#endif
#define BRUN_SVC_BORROWED_BINDING_DEFINED 1
#include <string.h>
#include "l400_service_borrowed_v1.h"
#include "l400_service_cobol_borrowed_v1.h"
static const uint8_t brun_svc_signature[] = "L400EXPORT1|{\"name\":\"RUN\",\"native_symbol\":\"borrowed_cob_root_v1\",\"semantic_version\":1,\"parameters\":[{\"name\":\"DELTA\",\"mode\":\"value\",\"scalar\":{\"kind\":\"decimal\",\"precision\":31,\"scale\":2}},{\"name\":\"NOTE\",\"mode\":\"copy_in_out\",\"scalar\":{\"kind\":\"character\",\"length\":8}},{\"name\":\"COUNT\",\"mode\":\"copy_out\",\"scalar\":{\"kind\":\"int16\"}},{\"name\":\"LOCAL\",\"mode\":\"copy_out\",\"scalar\":{\"kind\":\"int16\"}}],\"result\":{\"kind\":\"decimal\",\"precision\":31,\"scale\":2},\"context\":\"borrowed-imports-v1\"}";
enum { BRUN_SVC_INPUT_COUNT=2, BRUN_SVC_OUTPUT_COUNT=3, BRUN_SVC_HAS_RESULT=1 };
static inline int brun_svc_matches(const l400_service_call_v1 *c) {
 return c!=NULL && c->abi_version==L400_SERVICE_BORROWED_ABI && c->signature!=NULL && c->signature_length==sizeof(brun_svc_signature)-1u && c->input_count==BRUN_SVC_INPUT_COUNT && c->output_count==BRUN_SVC_OUTPUT_COUNT && memcmp(c->signature,brun_svc_signature,sizeof(brun_svc_signature)-1u)==0;
}
#ifdef __cplusplus
extern "C" {
#endif
uint32_t borrowed_cob_root_v1(void *,const l400_service_call_v1 *,const l400_service_cobol_borrowed_host_v1 *);
#ifdef __cplusplus
}
#endif
#endif
