/* Generated own borrowed service binding: C ABI2, not IBM ABI. */
#ifndef L400_SERVICE_BORROWED_BRD_SVC_4b7a7e916a700958_H
#define L400_SERVICE_BORROWED_BRD_SVC_4b7a7e916a700958_H
#ifdef BRD_SVC_BORROWED_BINDING_DEFINED
#error "Prefix reused for a different borrowed export/import"
#endif
#define BRD_SVC_BORROWED_BINDING_DEFINED 1
#include <string.h>
#include "l400_service_borrowed_v1.h"
#include "l400_service_cobol_borrowed_v1.h"
static const uint8_t brd_svc_signature[] = "L400EXPORT1|{\"name\":\"READ\",\"native_symbol\":\"borrowed_cob_read_v1\",\"semantic_version\":1,\"parameters\":[],\"result\":{\"kind\":\"decimal\",\"precision\":31,\"scale\":2},\"context\":\"borrowed-imports-v1\"}";
enum { BRD_SVC_INPUT_COUNT=0, BRD_SVC_OUTPUT_COUNT=0, BRD_SVC_HAS_RESULT=1 };
static inline int brd_svc_matches(const l400_service_call_v1 *c) {
 return c!=NULL && c->abi_version==L400_SERVICE_BORROWED_ABI && c->signature!=NULL && c->signature_length==sizeof(brd_svc_signature)-1u && c->input_count==BRD_SVC_INPUT_COUNT && c->output_count==BRD_SVC_OUTPUT_COUNT && memcmp(c->signature,brd_svc_signature,sizeof(brd_svc_signature)-1u)==0;
}
#ifdef __cplusplus
extern "C" {
#endif
uint32_t borrowed_cob_read_v1(void *,const l400_service_call_v1 *,const l400_service_cobol_borrowed_host_v1 *);
#ifdef __cplusplus
}
#endif
#endif
