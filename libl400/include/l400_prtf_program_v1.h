#ifndef L400_PRTF_PROGRAM_V1_H
#define L400_PRTF_PROGRAM_V1_H
#include <stddef.h>
#include "l400_prtf_records_v1.h"
#ifdef __cplusplus
extern "C" {
#endif
/* Generated main only: configuration is embedded; one explicit key per invocation.
 * Uses existing inherited job channel, never a new socket or identity. */
typedef int32_t (*l400_prtf_program_entry_v1)(const l400_prtf_context_v1 *const *);
int32_t l400_prtf_program_run_v1(const uint8_t *,size_t,const uint8_t *,size_t,
                               l400_prtf_program_entry_v1);
#ifdef __cplusplus
}
#endif
#endif
