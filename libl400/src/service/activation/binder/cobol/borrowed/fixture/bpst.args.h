/* Generated from a compiled L400TXT1 record. Do not edit offsets manually.
   C11: valid pointers/spans are owned by the caller. Getter output/needed must
   be disjoint from each other and the record. Setter text may alias record storage.
   Setters/readers handle ASCII drafts; use validate for complete typed values. */
#ifndef L400_GENERATED_BPST_56BBEED0FBE3D6EF_H
#define L400_GENERATED_BPST_56BBEED0FBE3D6EF_H
#ifdef BPST_BINDING_DEFINED
#error "Generated C prefix already used for a different binding"
#endif
#define BPST_BINDING_DEFINED 1
#include <stddef.h>
#include <stdint.h>
#include <string.h>
#include "l400_format_v1.h"
enum {
    BPST_RECORD_BYTES = 204,
    BPST_HEADER_BYTES = 106,
    BPST_FIELD_COUNT = 5,
    BPST_FIELD_P0_OFFSET = 106,
    BPST_FIELD_P0_WIDTH = 34,
    BPST_FIELD_P0_TYPE = 1,
    BPST_FIELD_P0_PRECISION = 0,
    BPST_FIELD_P0_SCALE = 0,
    BPST_FIELD_P0_USAGE = 0,
    BPST_FIELD_P1_OFFSET = 142,
    BPST_FIELD_P1_WIDTH = 8,
    BPST_FIELD_P1_TYPE = 1,
    BPST_FIELD_P1_PRECISION = 0,
    BPST_FIELD_P1_SCALE = 0,
    BPST_FIELD_P1_USAGE = 0,
    BPST_FIELD_P2_OFFSET = 152,
    BPST_FIELD_P2_WIDTH = 6,
    BPST_FIELD_P2_TYPE = 1,
    BPST_FIELD_P2_PRECISION = 0,
    BPST_FIELD_P2_SCALE = 0,
    BPST_FIELD_P2_USAGE = 0,
    BPST_FIELD_P3_OFFSET = 160,
    BPST_FIELD_P3_WIDTH = 6,
    BPST_FIELD_P3_TYPE = 1,
    BPST_FIELD_P3_PRECISION = 0,
    BPST_FIELD_P3_SCALE = 0,
    BPST_FIELD_P3_USAGE = 0,
    BPST_FIELD_RESULT_OFFSET = 168,
    BPST_FIELD_RESULT_WIDTH = 34,
    BPST_FIELD_RESULT_TYPE = 1,
    BPST_FIELD_RESULT_PRECISION = 0,
    BPST_FIELD_RESULT_SCALE = 0,
    BPST_FIELD_RESULT_USAGE = 0,
};
typedef struct { uint8_t bytes[BPST_RECORD_BYTES]; } bpst_record_v1;
static const uint8_t bpst_schema_prefix[BPST_HEADER_BYTES] = {
    76,52,84,49,100,0,76,52,48,48,84,88,84,49,124,50,
    124,65,82,71,83,124,80,48,58,65,58,51,52,58,48,58,
    48,58,48,58,48,124,80,49,58,65,58,56,58,48,58,48,
    58,48,58,51,54,124,80,50,58,65,58,54,58,48,58,48,
    58,48,58,52,54,124,80,51,58,65,58,54,58,48,58,48,
    58,48,58,53,52,124,82,69,83,85,76,84,58,65,58,51,
    52,58,48,58,48,58,48,58,54,50,
};

static inline int bpst_schema_matches(const bpst_record_v1 *record) {
    return record != NULL && memcmp(record->bytes, bpst_schema_prefix, BPST_HEADER_BYTES) == 0;
}
static inline uint32_t bpst_init(bpst_record_v1 *record) {
    if (record == NULL) return L400_FMT_ARGUMENT;
    memset(record->bytes, 0, BPST_RECORD_BYTES);
    memcpy(record->bytes, bpst_schema_prefix, BPST_HEADER_BYTES);
    return L400_FMT_OK;
}
static inline uint32_t bpst_write_slot(bpst_record_v1 *record, uint32_t offset, uint32_t width, const uint8_t *text, uint32_t length) {
    uint32_t i;
    if (record == NULL || (text == NULL && length != 0)) return L400_FMT_ARGUMENT;
    if (!bpst_schema_matches(record)) return L400_FMT_RECORD;
    if (offset < BPST_HEADER_BYTES || offset > BPST_RECORD_BYTES - 2u || width == 0 || width > BPST_RECORD_BYTES - offset - 2u) return L400_FMT_ARGUMENT;
    if (length > width) return L400_FMT_CAPACITY;
    for (i = 0; i < length; ++i) if (text[i] < 32 || text[i] > 126) return L400_FMT_RECORD;
    if (length != 0) memmove(record->bytes + offset + 2u, text, length);
    memset(record->bytes + offset + 2u + length, 0, width - length);
    record->bytes[offset] = (uint8_t)length;
    record->bytes[offset + 1u] = (uint8_t)(length >> 8);
    return L400_FMT_OK;
}
static inline uint32_t bpst_read_slot(const bpst_record_v1 *record, uint32_t offset, uint32_t width, uint8_t *output, uint32_t capacity, uint32_t *needed) {
    uint32_t length, i;
    if (record == NULL || needed == NULL) return L400_FMT_ARGUMENT;
    if (!bpst_schema_matches(record)) return L400_FMT_RECORD;
    if (offset < BPST_HEADER_BYTES || offset > BPST_RECORD_BYTES - 2u || width == 0 || width > BPST_RECORD_BYTES - offset - 2u) return L400_FMT_ARGUMENT;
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
static inline uint32_t bpst_validate(const bpst_record_v1 *record, const l400_format_request_v1 *request, uint32_t *bad_field) {
    if (record == NULL) return L400_FMT_ARGUMENT;
    if (!bpst_schema_matches(record)) {
        if (bad_field != NULL) *bad_field = UINT32_MAX;
        return L400_FMT_RECORD;
    }
    return l400_format_v1_validate(request, record->bytes, BPST_RECORD_BYTES, bad_field);
}
static inline uint32_t bpst_set_P0(bpst_record_v1 *record, const uint8_t *text, uint32_t length) {
    return bpst_write_slot(record, BPST_FIELD_P0_OFFSET, BPST_FIELD_P0_WIDTH, text, length);
}
static inline uint32_t bpst_get_P0(const bpst_record_v1 *record, uint8_t *output, uint32_t capacity, uint32_t *needed) {
    return bpst_read_slot(record, BPST_FIELD_P0_OFFSET, BPST_FIELD_P0_WIDTH, output, capacity, needed);
}
static inline uint32_t bpst_set_P1(bpst_record_v1 *record, const uint8_t *text, uint32_t length) {
    return bpst_write_slot(record, BPST_FIELD_P1_OFFSET, BPST_FIELD_P1_WIDTH, text, length);
}
static inline uint32_t bpst_get_P1(const bpst_record_v1 *record, uint8_t *output, uint32_t capacity, uint32_t *needed) {
    return bpst_read_slot(record, BPST_FIELD_P1_OFFSET, BPST_FIELD_P1_WIDTH, output, capacity, needed);
}
static inline uint32_t bpst_set_P2(bpst_record_v1 *record, const uint8_t *text, uint32_t length) {
    return bpst_write_slot(record, BPST_FIELD_P2_OFFSET, BPST_FIELD_P2_WIDTH, text, length);
}
static inline uint32_t bpst_get_P2(const bpst_record_v1 *record, uint8_t *output, uint32_t capacity, uint32_t *needed) {
    return bpst_read_slot(record, BPST_FIELD_P2_OFFSET, BPST_FIELD_P2_WIDTH, output, capacity, needed);
}
static inline uint32_t bpst_set_P3(bpst_record_v1 *record, const uint8_t *text, uint32_t length) {
    return bpst_write_slot(record, BPST_FIELD_P3_OFFSET, BPST_FIELD_P3_WIDTH, text, length);
}
static inline uint32_t bpst_get_P3(const bpst_record_v1 *record, uint8_t *output, uint32_t capacity, uint32_t *needed) {
    return bpst_read_slot(record, BPST_FIELD_P3_OFFSET, BPST_FIELD_P3_WIDTH, output, capacity, needed);
}
static inline uint32_t bpst_set_RESULT(bpst_record_v1 *record, const uint8_t *text, uint32_t length) {
    return bpst_write_slot(record, BPST_FIELD_RESULT_OFFSET, BPST_FIELD_RESULT_WIDTH, text, length);
}
static inline uint32_t bpst_get_RESULT(const bpst_record_v1 *record, uint8_t *output, uint32_t capacity, uint32_t *needed) {
    return bpst_read_slot(record, BPST_FIELD_RESULT_OFFSET, BPST_FIELD_RESULT_WIDTH, output, capacity, needed);
}

#endif
