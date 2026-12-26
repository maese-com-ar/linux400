/* Generated from a compiled L400TXT1 record. Do not edit offsets manually.
   C11: valid pointers/spans are owned by the caller. Getter output/needed must
   be disjoint from each other and the record. Setter text may alias record storage.
   Setters/readers handle ASCII drafts; use validate for complete typed values. */
#ifndef L400_GENERATED_CRD_E585370B332EF860_H
#define L400_GENERATED_CRD_E585370B332EF860_H
#ifdef CRD_BINDING_DEFINED
#error "Generated C prefix already used for a different binding"
#endif
#define CRD_BINDING_DEFINED 1
#include <stddef.h>
#include <stdint.h>
#include <string.h>
#include "l400_format_v1.h"
enum {
    CRD_RECORD_BYTES = 77,
    CRD_HEADER_BYTES = 41,
    CRD_FIELD_COUNT = 1,
    CRD_FIELD_RESULT_OFFSET = 41,
    CRD_FIELD_RESULT_WIDTH = 34,
    CRD_FIELD_RESULT_TYPE = 1,
    CRD_FIELD_RESULT_PRECISION = 0,
    CRD_FIELD_RESULT_SCALE = 0,
    CRD_FIELD_RESULT_USAGE = 0,
};
typedef struct { uint8_t bytes[CRD_RECORD_BYTES]; } crd_record_v1;
static const uint8_t crd_schema_prefix[CRD_HEADER_BYTES] = {
    76,52,84,49,35,0,76,52,48,48,84,88,84,49,124,50,
    124,65,82,71,83,124,82,69,83,85,76,84,58,65,58,51,
    52,58,48,58,48,58,48,58,48,
};

static inline int crd_schema_matches(const crd_record_v1 *record) {
    return record != NULL && memcmp(record->bytes, crd_schema_prefix, CRD_HEADER_BYTES) == 0;
}
static inline uint32_t crd_init(crd_record_v1 *record) {
    if (record == NULL) return L400_FMT_ARGUMENT;
    memset(record->bytes, 0, CRD_RECORD_BYTES);
    memcpy(record->bytes, crd_schema_prefix, CRD_HEADER_BYTES);
    return L400_FMT_OK;
}
static inline uint32_t crd_write_slot(crd_record_v1 *record, uint32_t offset, uint32_t width, const uint8_t *text, uint32_t length) {
    uint32_t i;
    if (record == NULL || (text == NULL && length != 0)) return L400_FMT_ARGUMENT;
    if (!crd_schema_matches(record)) return L400_FMT_RECORD;
    if (offset < CRD_HEADER_BYTES || offset > CRD_RECORD_BYTES - 2u || width == 0 || width > CRD_RECORD_BYTES - offset - 2u) return L400_FMT_ARGUMENT;
    if (length > width) return L400_FMT_CAPACITY;
    for (i = 0; i < length; ++i) if (text[i] < 32 || text[i] > 126) return L400_FMT_RECORD;
    if (length != 0) memmove(record->bytes + offset + 2u, text, length);
    memset(record->bytes + offset + 2u + length, 0, width - length);
    record->bytes[offset] = (uint8_t)length;
    record->bytes[offset + 1u] = (uint8_t)(length >> 8);
    return L400_FMT_OK;
}
static inline uint32_t crd_read_slot(const crd_record_v1 *record, uint32_t offset, uint32_t width, uint8_t *output, uint32_t capacity, uint32_t *needed) {
    uint32_t length, i;
    if (record == NULL || needed == NULL) return L400_FMT_ARGUMENT;
    if (!crd_schema_matches(record)) return L400_FMT_RECORD;
    if (offset < CRD_HEADER_BYTES || offset > CRD_RECORD_BYTES - 2u || width == 0 || width > CRD_RECORD_BYTES - offset - 2u) return L400_FMT_ARGUMENT;
    length = (uint32_t)record->bytes[offset] | ((uint32_t)record->bytes[offset + 1u] << 8);
    if (length > width) return L400_FMT_RECORD;
    for (i = 0; i < length; ++i) if (record->bytes[offset + 2u + i] < 32 || record->bytes[offset + 2u + i] > 126) return L400_FMT_RECORD;
    for (i = length; i < width; ++i) if (record->bytes[offset + 2u + i] != 0) return L400_FMT_RECORD;
    *needed = length;
    if (capacity < length) return L400_FMT_CAPACITY;
    if (output == NULL && length != 0) return L400_FMT_ARGUMENT;
    if (length != 0) memmove(output, record->bytes + offset + 2u, length);
    return L400_FMT_OK;
}
static inline uint32_t crd_validate(const crd_record_v1 *record, const l400_format_request_v1 *request, uint32_t *bad_field) {
    if (record == NULL) return L400_FMT_ARGUMENT;
    if (!crd_schema_matches(record)) {
        if (bad_field != NULL) *bad_field = UINT32_MAX;
        return L400_FMT_RECORD;
    }
    return l400_format_v1_validate(request, record->bytes, CRD_RECORD_BYTES, bad_field);
}
static inline uint32_t crd_set_RESULT(crd_record_v1 *record, const uint8_t *text, uint32_t length) {
    return crd_write_slot(record, CRD_FIELD_RESULT_OFFSET, CRD_FIELD_RESULT_WIDTH, text, length);
}
static inline uint32_t crd_get_RESULT(const crd_record_v1 *record, uint8_t *output, uint32_t capacity, uint32_t *needed) {
    return crd_read_slot(record, CRD_FIELD_RESULT_OFFSET, CRD_FIELD_RESULT_WIDTH, output, capacity, needed);
}

#endif
