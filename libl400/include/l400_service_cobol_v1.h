#ifndef L400_SERVICE_COBOL_V1_H
#define L400_SERVICE_COBOL_V1_H
#include "l400_service_v1.h"
#ifdef __cplusplus
extern "C" {
#endif
typedef struct { uint8_t *data; uint32_t length; } l400_service_cobol_state_v1;
typedef uint32_t (*l400_service_cobol_invoke_v1)(void *, uint8_t *, uint32_t);
typedef struct {uint32_t abi_version; void *context; l400_service_cobol_invoke_v1 call;} l400_service_cobol_host_v1;
uint32_t l400_service_cobol_call_v1(const l400_service_cobol_host_v1 *const *host, uint8_t *record, const uint32_t *length);
/* GnuCOBOL BY REFERENCE: address of host POINTER field, caller-owned generated
   frame, native BINARY-LONG UNSIGNED length field. All spans/descriptors/context
   must be valid/aligned/disjoint and borrowed in the host scope on its owning thread. On error the
   entire caller frame stays intact. Provider state/effects are not rolled back.
   No init/tidy/lookup, retained pointer, SQL or credentials in this shim. */
#ifdef __cplusplus
}
#endif
#endif
