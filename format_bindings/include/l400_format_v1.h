#ifndef L400_FORMAT_V1_H
#define L400_FORMAT_V1_H
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif
enum { L400_FMT_OK=0, L400_FMT_ARGUMENT=1, L400_FMT_SOURCE=2,
       L400_FMT_FORMAT=3, L400_FMT_CAPACITY=4, L400_FMT_RECORD=5, L400_FMT_INTERNAL=6 };
enum { L400_FMT_DSPF=1, L400_FMT_PRTF=2 };
enum { L400_FMT_CHAR=1, L400_FMT_DECIMAL=2 };
enum { L400_FMT_OUTPUT=0, L400_FMT_INPUT=1, L400_FMT_BOTH=2 };
typedef struct {
    const uint8_t *source;
    uint32_t source_len;
    uint32_t kind;
    const uint8_t *format;
    uint32_t format_len;
} l400_format_request_v1;
typedef struct {
    uint8_t name[11]; /* ASCII, NUL terminated. */
    uint32_t data_type, offset, width, precision, scale, usage;
} l400_format_field_v1;
/* Spans must be valid for their declared sizes, aligned and disjoint. No
   pointer ownership is transferred. Request/source/name and metadata outputs
   are required. Descriptor/record output may be NULL for a capacity query.
   No Linux/400 command, object, job, terminal or spool operation is performed. */
uint32_t l400_format_v1_describe(const l400_format_request_v1 *,
    l400_format_field_v1 *, uint32_t capacity, uint32_t *count, uint32_t *record_bytes);
/* Prepares header/zero slots, not a complete valid record. On CAPACITY only
   *needed changes. Each slot starts with u16 LE used length, followed by width
   bytes. Fill all named values; unused bytes must stay zero. */
uint32_t l400_format_v1_init(const l400_format_request_v1 *, uint8_t *,
    uint32_t capacity, uint32_t *needed);
/* Complete values only, not editable drafts. bad_field is optional and returns
   a zero-based descriptor index, or UINT32_MAX for a schema/header error. */
uint32_t l400_format_v1_validate(const l400_format_request_v1 *, const uint8_t *,
    uint32_t length, uint32_t *bad_field);
#ifdef __cplusplus
}
#endif
#endif
