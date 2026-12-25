#ifndef L400_PRTF_RECORDS_V1_H
#define L400_PRTF_RECORDS_V1_H
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif
/* Borrowed caller-owned context, same thread, non-reentrant, no retention or
 * mutation. Only records cross this boundary: no job, credentials or OUTQ.
 * role 1=header once before details, 2=detail. All scalar args BY REFERENCE
 * and context is the address of the borrowed context pointer, for GnuCOBOL. */
typedef uint32_t (*l400_prtf_emit_v1)(void *, uint32_t, const uint8_t *, uint32_t);
typedef struct {
    uint32_t abi_version;
    uint32_t reserved;
    void *data;
    l400_prtf_emit_v1 emit;
} l400_prtf_context_v1;
uint32_t l400_prtf_record_v1(const l400_prtf_context_v1 *const *context,
                           const uint32_t *role, const uint8_t *record,
                           const uint32_t *record_bytes);
#ifdef __cplusplus
}
#endif
#endif
