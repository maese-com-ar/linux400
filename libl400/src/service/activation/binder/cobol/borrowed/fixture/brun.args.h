/* Generated from a compiled L400TXT1 record. Do not edit offsets manually.
   C11: valid pointers/spans are owned by the caller. Getter output/needed must
   be disjoint from each other and the record. Setter text may alias record storage.
   Setters/readers handle ASCII drafts; use validate for complete typed values. */
#ifndef L400_GENERATED_BRUN_56BBEED0FBE3D6EF_H
#define L400_GENERATED_BRUN_56BBEED0FBE3D6EF_H
#ifdef BRUN_BINDING_DEFINED
#error "Generated C prefix already used for a different binding"
#endif
#define BRUN_BINDING_DEFINED 1
#include <stddef.h>
#include <stdint.h>
#include <string.h>
#include "l400_format_v1.h"
enum {
    BRUN_RECORD_BYTES = 204,
    BRUN_HEADER_BYTES = 106,
    BRUN_FIELD_COUNT = 5,
    BRUN_FIELD_P0_OFFSET = 106,
    BRUN_FIELD_P0_WIDTH = 34,
    BRUN_FIELD_P0_TYPE = 1,
    BRUN_FIELD_P0_PRECISION = 0,
    BRUN_FIELD_P0_SCALE = 0,
    BRUN_FIELD_P0_USAGE = 0,
    BRUN_FIELD_P1_OFFSET = 142,
    BRUN_FIELD_P1_WIDTH = 8,
    BRUN_FIELD_P1_TYPE = 1,
    BRUN_FIELD_P1_PRECISION = 0,
    BRUN_FIELD_P1_SCALE = 0,
    BRUN_FIELD_P1_USAGE = 0,
    BRUN_FIELD_P2_OFFSET = 152,
    BRUN_FIELD_P2_WIDTH = 6,
    BRUN_FIELD_P2_TYPE = 1,
    BRUN_FIELD_P2_PRECISION = 0,
    BRUN_FIELD_P2_SCALE = 0,
    BRUN_FIELD_P2_USAGE = 0,
    BRUN_FIELD_P3_OFFSET = 160,
    BRUN_FIELD_P3_WIDTH = 6,
    BRUN_FIELD_P3_TYPE = 1,
    BRUN_FIELD_P3_PRECISION = 0,
    BRUN_FIELD_P3_SCALE = 0,
    BRUN_FIELD_P3_USAGE = 0,
    BRUN_FIELD_RESULT_OFFSET = 168,
    BRUN_FIELD_RESULT_WIDTH = 34,
    BRUN_FIELD_RESULT_TYPE = 1,
    BRUN_FIELD_RESULT_PRECISION = 0,
    BRUN_FIELD_RESULT_SCALE = 0,
    BRUN_FIELD_RESULT_USAGE = 0,
};
typedef struct { uint8_t bytes[BRUN_RECORD_BYTES]; } brun_record_v1;
static const uint8_t brun_schema_prefix[BRUN_HEADER_BYTES] = {
    76,52,84,49,100,0,76,52,48,48,84,88,84,49,124,50,
    124,65,82,71,83,124,80,48,58,65,58,51,52,58,48,58,
    48,58,48,58,48,124,80,49,58,65,58,56,58,48,58,48,
    58,48,58,51,54,124,80,50,58,65,58,54,58,48,58,48,
    58,48,58,52,54,124,80,51,58,65,58,54,58,48,58,48,
    58,48,58,53,52,124,82,69,83,85,76,84,58,65,58,51,
    52,58,48,58,48,58,48,58,54,50,
};

static inline int brun_schema_matches(const brun_record_v1 *record) {
    return record != NULL && memcmp(record->bytes, brun_schema_prefix, BRUN_HEADER_BYTES) == 0;
}
static inline uint32_t brun_init(brun_record_v1 *record) {
    if (record == NULL) return L400_FMT_ARGUMENT;
    memset(record->bytes, 0, BRUN_RECORD_BYTES);
    memcpy(record->bytes, brun_schema_prefix, BRUN_HEADER_BYTES);
    return L400_FMT_OK;
}
static inline uint32_t brun_write_slot(brun_record_v1 *record, uint32_t offset, uint32_t width, const uint8_t *text, uint32_t length) {
    uint32_t i;
    if (record == NULL || (text == NULL && length != 0)) return L400_FMT_ARGUMENT;
    if (!brun_schema_matches(record)) return L400_FMT_RECORD;
    if (offset < BRUN_HEADER_BYTES || offset > BRUN_RECORD_BYTES - 2u || width == 0 || width > BRUN_RECORD_BYTES - offset - 2u) return L400_FMT_ARGUMENT;
    if (length > width) return L400_FMT_CAPACITY;
    for (i = 0; i < length; ++i) if (text[i] < 32 || text[i] > 126) return L400_FMT_RECORD;
    if (length != 0) memmove(record->bytes + offset + 2u, text, length);
    memset(record->bytes + offset + 2u + length, 0, width - length);
    record->bytes[offset] = (uint8_t)length;
    record->bytes[offset + 1u] = (uint8_t)(length >> 8);
    return L400_FMT_OK;
}
static inline uint32_t brun_read_slot(const brun_record_v1 *record, uint32_t offset, uint32_t width, uint8_t *output, uint32_t capacity, uint32_t *needed) {
    uint32_t length, i;
    if (record == NULL || needed == NULL) return L400_FMT_ARGUMENT;
    if (!brun_schema_matches(record)) return L400_FMT_RECORD;
    if (offset < BRUN_HEADER_BYTES || offset > BRUN_RECORD_BYTES - 2u || width == 0 || width > BRUN_RECORD_BYTES - offset - 2u) return L400_FMT_ARGUMENT;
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
static inline uint32_t brun_validate(const brun_record_v1 *record, const l400_format_request_v1 *request, uint32_t *bad_field) {
    if (record == NULL) return L400_FMT_ARGUMENT;
    if (!brun_schema_matches(record)) {
        if (bad_field != NULL) *bad_field = UINT32_MAX;
        return L400_FMT_RECORD;
    }
    return l400_format_v1_validate(request, record->bytes, BRUN_RECORD_BYTES, bad_field);
}
static inline uint32_t brun_set_P0(brun_record_v1 *record, const uint8_t *text, uint32_t length) {
    return brun_write_slot(record, BRUN_FIELD_P0_OFFSET, BRUN_FIELD_P0_WIDTH, text, length);
}
static inline uint32_t brun_get_P0(const brun_record_v1 *record, uint8_t *output, uint32_t capacity, uint32_t *needed) {
    return brun_read_slot(record, BRUN_FIELD_P0_OFFSET, BRUN_FIELD_P0_WIDTH, output, capacity, needed);
}
static inline uint32_t brun_set_P1(brun_record_v1 *record, const uint8_t *text, uint32_t length) {
    return brun_write_slot(record, BRUN_FIELD_P1_OFFSET, BRUN_FIELD_P1_WIDTH, text, length);
}
static inline uint32_t brun_get_P1(const brun_record_v1 *record, uint8_t *output, uint32_t capacity, uint32_t *needed) {
    return brun_read_slot(record, BRUN_FIELD_P1_OFFSET, BRUN_FIELD_P1_WIDTH, output, capacity, needed);
}
static inline uint32_t brun_set_P2(brun_record_v1 *record, const uint8_t *text, uint32_t length) {
    return brun_write_slot(record, BRUN_FIELD_P2_OFFSET, BRUN_FIELD_P2_WIDTH, text, length);
}
static inline uint32_t brun_get_P2(const brun_record_v1 *record, uint8_t *output, uint32_t capacity, uint32_t *needed) {
    return brun_read_slot(record, BRUN_FIELD_P2_OFFSET, BRUN_FIELD_P2_WIDTH, output, capacity, needed);
}
static inline uint32_t brun_set_P3(brun_record_v1 *record, const uint8_t *text, uint32_t length) {
    return brun_write_slot(record, BRUN_FIELD_P3_OFFSET, BRUN_FIELD_P3_WIDTH, text, length);
}
static inline uint32_t brun_get_P3(const brun_record_v1 *record, uint8_t *output, uint32_t capacity, uint32_t *needed) {
    return brun_read_slot(record, BRUN_FIELD_P3_OFFSET, BRUN_FIELD_P3_WIDTH, output, capacity, needed);
}
static inline uint32_t brun_set_RESULT(brun_record_v1 *record, const uint8_t *text, uint32_t length) {
    return brun_write_slot(record, BRUN_FIELD_RESULT_OFFSET, BRUN_FIELD_RESULT_WIDTH, text, length);
}
static inline uint32_t brun_get_RESULT(const brun_record_v1 *record, uint8_t *output, uint32_t capacity, uint32_t *needed) {
    return brun_read_slot(record, BRUN_FIELD_RESULT_OFFSET, BRUN_FIELD_RESULT_WIDTH, output, capacity, needed);
}

#endif
