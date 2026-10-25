/* Generated own borrowed service binding: C ABI2, not IBM ABI. */
#ifndef L400_SERVICE_BORROWED_MCOB_SVC_4ec18dbfac88ae0a_H
#define L400_SERVICE_BORROWED_MCOB_SVC_4ec18dbfac88ae0a_H
#ifdef MCOB_SVC_BORROWED_BINDING_DEFINED
#error "Prefix reused for a different borrowed export/import"
#endif
#define MCOB_SVC_BORROWED_BINDING_DEFINED 1
#include <string.h>
#include "l400_service_borrowed_v1.h"
#include "l400_service_cobol_borrowed_v1.h"
static const uint8_t mcob_svc_signature[] = "L400EXPORT1|{\"name\":\"RUN\",\"native_symbol\":\"mixed_cobol_run_v1\",\"semantic_version\":1,\"parameters\":[{\"name\":\"DELTA\",\"mode\":\"value\",\"scalar\":{\"kind\":\"decimal\",\"precision\":31,\"scale\":2}},{\"name\":\"NOTE\",\"mode\":\"copy_in_out\",\"scalar\":{\"kind\":\"character\",\"length\":8}},{\"name\":\"COUNT\",\"mode\":\"copy_in_out\",\"scalar\":{\"kind\":\"int16\"}},{\"name\":\"LOCAL\",\"mode\":\"copy_in_out\",\"scalar\":{\"kind\":\"int16\"}}],\"result\":{\"kind\":\"decimal\",\"precision\":31,\"scale\":2},\"context\":\"borrowed-imports-v1\"}";
enum { MCOB_SVC_INPUT_COUNT=4, MCOB_SVC_OUTPUT_COUNT=3, MCOB_SVC_HAS_RESULT=1 };
static inline int mcob_svc_matches(const l400_service_call_v1 *c) {
 return c!=NULL && c->abi_version==L400_SERVICE_BORROWED_ABI && c->signature!=NULL && c->signature_length==sizeof(mcob_svc_signature)-1u && c->input_count==MCOB_SVC_INPUT_COUNT && c->output_count==MCOB_SVC_OUTPUT_COUNT && memcmp(c->signature,mcob_svc_signature,sizeof(mcob_svc_signature)-1u)==0;
}
#ifdef __cplusplus
extern "C" {
#endif
uint32_t mixed_cobol_run_v1(void *,const l400_service_call_v1 *,const l400_service_cobol_borrowed_host_v1 *);
#ifdef __cplusplus
}
#endif
#endif
