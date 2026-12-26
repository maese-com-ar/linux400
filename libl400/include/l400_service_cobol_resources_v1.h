#ifndef L400_SERVICE_COBOL_RESOURCES_V1_H
#define L400_SERVICE_COBOL_RESOURCES_V1_H
#include "l400_service_resources_v1.h"
#ifdef __cplusplus
extern "C" {
#endif
typedef struct {uint8_t *data;uint32_t length;} l400_service_cobol_resources_state_v1;
typedef struct {
 uint32_t abi_version;void *context;
 uint32_t (*work)(void *,uint64_t);
 uint32_t (*enter)(void *);
 uint32_t (*leave)(void *);
 uint32_t (*call)(void *,const uint8_t *,uint32_t,uint8_t *,uint32_t);
} l400_service_cobol_resources_host_v1;
uint32_t l400_service_cobol_resources_work_v1(const l400_service_cobol_resources_host_v1 *const *,const uint64_t *);
uint32_t l400_service_cobol_resources_call_v1(const l400_service_cobol_resources_host_v1 *const *,const uint8_t *,const uint32_t *,uint8_t *,const uint32_t *);
/* Explicit ABI3 host, never a cast of the legacy COBOL/ABI1 or ABI2 host. All parameters
   are GnuCOBOL BY REFERENCE: host POINTER field, native unsigned BINARY-DOUBLE
   work units / BINARY-LONG lengths, bounded alias and generated complete frame.
   Alias and frame inputs are snapshotted; the whole frame is accepted once.
   On error caller frame bytes are intact, previous native effects may remain.
   Host and linkage are borrowed only for this synchronous entry on the runtime
   thread. No pointer retention, globals, lookup, init/tidy, credentials or SQL.
   Use only reviewed local modules and canonical text. The host provides
   no isolation from linked C code. */
#ifdef __cplusplus
}
#endif
#endif
