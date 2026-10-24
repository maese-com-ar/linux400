#include "header.h"
#include "detail.h"
#include "l400_prtf_records_v1.h"
#include <string.h>
int prtf_c_fixture(const l400_prtf_context_v1 *const *context) {
    hdr_record_v1 header;
    dtl_record_v1 detail;
    const char *amounts[] = {"9007199254740992.13", "0.07", "-0.10", "0.10"};
    const char *quantities[] = {"1", "2", "3", "4"};
    uint32_t role = 1, size = HDR_RECORD_BYTES;
    unsigned i;
    if (hdr_init(&header) || hdr_set_QUERY(&header, (const uint8_t *)"NATIVE", 6)) return 10;
    if (l400_prtf_record_v1(context, &role, header.bytes, &size)) return 11;
    role = 2; size = DTL_RECORD_BYTES;
    for (i = 0; i < 4; ++i) {
        if (dtl_init(&detail) || dtl_set_ID(&detail, (const uint8_t *)"ORDER", 5) ||
            dtl_set_NAME(&detail, (const uint8_t *)"Synthetic order", 15) ||
            dtl_set_PRICE(&detail, (const uint8_t *)"1.00", 4) ||
            dtl_set_QTY(&detail, (const uint8_t *)quantities[i], (uint32_t)strlen(quantities[i])) ||
            dtl_set_AMOUNT(&detail, (const uint8_t *)amounts[i], (uint32_t)strlen(amounts[i]))) return 12;
        if (l400_prtf_record_v1(context, &role, detail.bytes, &size)) return 13;
    }
    return 0;
}
int prtf_c_ignored_error(const l400_prtf_context_v1 *const *context) {
    uint32_t role = 99, size = 0;
    (void)l400_prtf_record_v1(context, &role, NULL, &size);
    return 0; /* The Rust owner must retain the callback failure. */
}
