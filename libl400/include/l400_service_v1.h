#ifndef L400_SERVICE_V1_H
#define L400_SERVICE_V1_H
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif
enum {
    L400_SERVICE_OK=0, L400_SERVICE_ARGUMENT=1, L400_SERVICE_CONTRACT=2,
    L400_SERVICE_INPUT=3, L400_SERVICE_CAPACITY=4, L400_SERVICE_PROVIDER=5,
    L400_SERVICE_DENIED=6, L400_SERVICE_STATE=7, L400_SERVICE_INTERNAL=8
};
typedef struct { uint32_t formal; const uint8_t *data; uint32_t length; } l400_service_input_v1;
typedef struct { uint32_t formal; uint8_t *data; uint32_t capacity; uint32_t length; } l400_service_output_v1;
typedef struct {
    uint32_t abi_version;
    const uint8_t *signature;
    uint32_t signature_length;
    const l400_service_input_v1 *inputs;
    uint32_t input_count;
    l400_service_output_v1 *outputs;
    uint32_t output_count;
    l400_service_output_v1 *result;
} l400_service_call_v1;
typedef uint32_t (*l400_service_entry_v1)(void *state, const l400_service_call_v1 *call);
typedef uint32_t (*l400_service_invoke_v1)(void *context, const l400_service_call_v1 *call);
typedef struct { uint32_t abi_version; void *context; l400_service_invoke_v1 invoke; } l400_service_host_v1;
/* Same-host C ABI1 canonical text, explicit full L400EXPORT1 signature. Formal
   indices follow declaration order; result formal=UINT32_MAX, NULL for void.
   Caller owns valid aligned call/descriptor spans and readable/writable data.
   Calls, host/context, descriptors and signature are disjoint from all other
   spans. Input data may alias outputs: inputs are copied before native entry.
   Output written ranges (including result) must be disjoint. Counts<=16 and
   capacity<=65536. On nonzero return every caller output byte/length is intact;
   provider state/effects are NOT rolled back. No NUL terminators or truncation.
   CHAR is padded ASCII, DECIMAL/INT16 canonical exact text, IND uses *ON or *OFF.
   COPY_IN_OUT is copy-back, NOT a live reference; no SQL NULL/arrays/pointers.
   Provider owns no call buffers, may set only bytes within supplied output
   capacities and output length; it cannot alter descriptor IDs/pointers/caps.
   No pointer retention, unwind, implicit cleanup, authentication or credentials.
   Host/context are borrowed only until the enclosing host callback returns;
   invoking an expired/forged context is invalid. No cross-process pointers.
   This API neither validates arbitrary memory accessibility nor sandboxes C. */
#ifdef __cplusplus
}
#endif
#endif
