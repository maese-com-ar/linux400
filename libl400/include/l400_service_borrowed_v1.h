#ifndef L400_SERVICE_BORROWED_V1_H
#define L400_SERVICE_BORROWED_V1_H
#include "l400_service_v1.h"
#ifdef __cplusplus
extern "C" {
#endif
/* Profile borrowed-imports-v1 uses explicit same-host C ABI2 (never ABI1). */
enum { L400_SERVICE_BORROWED_ABI=2, L400_SERVICE_BORROWED_REJECTED=9 };
typedef uint32_t (*l400_service_borrowed_work_v1)(void *, uint64_t);
typedef uint32_t (*l400_service_borrowed_scope_v1)(void *);
typedef uint32_t (*l400_service_borrowed_invoke_v1)(void *,const uint8_t *,uint32_t,const l400_service_call_v1 *);
typedef struct {
    uint32_t abi_version;
    void *context;
    l400_service_borrowed_work_v1 work;
    l400_service_borrowed_scope_v1 enter;
    l400_service_borrowed_scope_v1 leave;
    l400_service_borrowed_invoke_v1 invoke;
} l400_service_borrowed_host_v1;
typedef uint32_t (*l400_service_borrowed_entry_v1)(void *,const l400_service_call_v1 *,const l400_service_borrowed_host_v1 *);
/* The ABI1 scalar/call spans and disjointness rules remain; call.abi_version=2
   and every signature declares borrowed-imports-v1. Host/callback context are
   borrowed exclusively for this single synchronous entry, never retained,
   serialized, forged or used from another thread. Do not modify the host.
   Invoke selects only an explicit declared alias and its full pinned contract.
   Work is positive cooperative units; scopes share graph+local depth. No reset,
   refund, globals, credentials, implicit imports, SQL or installed dispatcher.
   A caught budget/scope/undeclared-import rejection stays rejected (status9).
   All output byte/length copies are staged, checked and accepted together;
   native state/effects already made are never rolled back. Memory accessibility
   is the trusted own producer/caller's responsibility; this is not a C sandbox.
   Same-host layout and exact crate/toolchain association, not IBM/ILE ABI. */
#ifdef __cplusplus
}
#endif
#endif
