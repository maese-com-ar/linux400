#ifndef L400_DSPF_RESPONSE_V1_H
#define L400_DSPF_RESPONSE_V1_H
#include "l400_format_v1.h"
#ifdef __cplusplus
extern "C" {
#endif
/* L4DRSP1, entirely caller-owned memory. Every scalar length/capacity is passed
   by reference for direct C/GnuCOBOL calls. Spans must be valid for these sizes;
   scalar pointers must be aligned. row may be NULL only when *row_len == 0,
   with *max_rows == 0. No output, ownership, runtime or terminal operations.
   Validates all main/subfile L400TXT1 values and key/indicator against DDS. */
uint32_t l400_dspf_response_v1_validate(
    const uint8_t *source, const uint32_t *source_len,
    const uint8_t *format, const uint32_t *format_len,
    const uint8_t *row, const uint32_t *row_len, const uint32_t *max_rows,
    const uint8_t *wire, const uint32_t *wire_len);
#ifdef __cplusplus
}
#endif
#endif
