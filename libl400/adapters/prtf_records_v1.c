#include "l400_prtf_records_v1.h"
#include <stddef.h>
uint32_t l400_prtf_record_v1(const l400_prtf_context_v1 *const *context,
                           const uint32_t *role, const uint8_t *record,
                           const uint32_t *record_bytes) {
    const l400_prtf_context_v1 *value;
    if (context == NULL || *context == NULL || role == NULL || record_bytes == NULL)
        return 1;
    value = *context;
    if (value->abi_version != 1 || value->reserved != 0 ||
        value->data == NULL || value->emit == NULL)
        return 1;
    return value->emit(value->data, *role, record, *record_bytes);
}
