#ifndef L400_SERVICE_RESOURCES_V1_H
#define L400_SERVICE_RESOURCES_V1_H
#include "l400_service_v1.h"
#ifdef __cplusplus
extern "C" {
#endif
/* Explicit local ABI3: never cast an ABI1/2 entry or host to these types.
   Call uses existing scalar spans with abi_version=3 and full resource-profile
   signature. Only declared typed imports are callable. SQL/DSPF resources remain
   caller-owned inside the host's reviewed Rust providers, not native pointers,
   a new session, raw SQL callback or a credential/authorization token.
   Host/context borrowed for this synchronous entry only: same thread, exclusive,
   no retention, serialization, mutation, reentry or unwind across C boundaries.
   Own reviewed code and valid accessible spans are required; not a C sandbox.
   Shared work/depth/calls and A3/E2 apply. Error does not undo previous effects.
   SQL uncertainty cannot be caught and converted into an accepted root success.
   All copy-out spans/lengths are accepted together after host validation. */
enum { L400_SERVICE_RESOURCES_ABI=3, L400_SERVICE_RESOURCES_REJECTED=9 };
typedef struct {
    uint32_t abi_version;
    void *context;
    uint32_t (*work)(void *,uint64_t);
    uint32_t (*enter)(void *);
    uint32_t (*leave)(void *);
    uint32_t (*invoke)(void *,const uint8_t *,uint32_t,const l400_service_call_v1 *);
} l400_service_resources_host_v1;
typedef uint32_t (*l400_service_resources_entry_v1)(void *,const l400_service_call_v1 *,const l400_service_resources_host_v1 *);
#ifdef __cplusplus
}
#endif
#endif
