use crate::{BindingError, RecordBinding, Status, error};
use l400_prtf::DataType;
use std::fmt::Write;

/// A caller-owned namespace; the l400 namespace belongs to the SDK.
pub fn validate_c_prefix(prefix: &str) -> Result<(), BindingError> {
    if prefix.is_empty()
        || prefix.len() > 40
        || !prefix.as_bytes()[0].is_ascii_lowercase()
        || !prefix
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        || prefix.ends_with('_')
        || prefix.contains("__")
        || prefix == "l400"
        || prefix.starts_with("l400_")
    {
        return Err(error(
            Status::InvalidArgument,
            "C prefix requires 1-40 lowercase ASCII letters/digits/underscores, starting with a letter; no trailing/double underscore or reserved l400 namespace",
        ));
    }
    Ok(())
}

impl RecordBinding {
    /// Generate a C11 record and accessors from the compiled record contract.
    /// Setters edit ASCII drafts; full logical validation uses the Rust C API.
    pub fn c_header(&self, prefix: &str) -> Result<String, BindingError> {
        validate_c_prefix(prefix)?;
        let upper = prefix.to_ascii_uppercase();
        // Only a preprocessor guard key. Record compatibility checks every
        // signature byte; this identifier is not a trust/signature mechanism.
        let guard_key = self
            .signature()
            .bytes()
            .fold(0xcbf29ce484222325_u64, |h, b| {
                (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
            });
        let guard = format!("L400_GENERATED_{upper}_{guard_key:016X}_H");
        let header_len = 6 + self.signature().len();
        let initialized = self.initialize();
        let mut header_data = String::new();
        for chunk in initialized[..header_len].chunks(16) {
            header_data.push_str("    ");
            for byte in chunk {
                write!(header_data, "{byte},").expect("String write");
            }
            header_data.push('\n');
        }
        let mut declarations = String::new();
        let mut accessors = String::new();
        for field in self.fields() {
            let name = field.name();
            let (tag, precision, scale) = match field.kind() {
                DataType::Character { .. } => (1, 0, 0),
                DataType::Decimal { precision, scale } => (2, *precision, *scale),
                _ => unreachable!("named fields only"),
            };
            for (label, value) in [
                ("OFFSET", field.offset() as u32),
                ("WIDTH", field.width() as u32),
                ("TYPE", tag),
                ("PRECISION", precision),
                ("SCALE", scale),
                ("USAGE", field.usage()),
            ] {
                writeln!(declarations, "    {upper}_FIELD_{name}_{label} = {value},")
                    .expect("String write");
            }
            writeln!(accessors,"static inline uint32_t {prefix}_set_{name}({prefix}_record_v1 *record, const uint8_t *text, uint32_t length) {{\n    return {prefix}_write_slot(record, {upper}_FIELD_{name}_OFFSET, {upper}_FIELD_{name}_WIDTH, text, length);\n}}").expect("String write");
            writeln!(accessors,"static inline uint32_t {prefix}_get_{name}(const {prefix}_record_v1 *record, uint8_t *output, uint32_t capacity, uint32_t *needed) {{\n    return {prefix}_read_slot(record, {upper}_FIELD_{name}_OFFSET, {upper}_FIELD_{name}_WIDTH, output, capacity, needed);\n}}").expect("String write");
        }
        Ok(TEMPLATE
            .replace("$GUARD", &guard)
            .replace("$P", prefix)
            .replace("$U", &upper)
            .replace("$RECORD_BYTES", &self.record_len().to_string())
            .replace("$HEADER_BYTES", &header_len.to_string())
            .replace("$FIELD_COUNT", &self.fields().len().to_string())
            .replace("$FIELD_DECLS", &declarations)
            .replace("$HEADER_DATA", &header_data)
            .replace("$ACCESSORS", &accessors))
    }
}

const TEMPLATE: &str = r#"/* Generated from a compiled L400TXT1 record. Do not edit offsets manually.
   C11: valid pointers/spans are owned by the caller. Getter output/needed must
   be disjoint from each other and the record. Setter text may alias record storage.
   Setters/readers handle ASCII drafts; use validate for complete typed values. */
#ifndef $GUARD
#define $GUARD
#ifdef $U_BINDING_DEFINED
#error "Generated C prefix already used for a different binding"
#endif
#define $U_BINDING_DEFINED 1
#include <stddef.h>
#include <stdint.h>
#include <string.h>
#include "l400_format_v1.h"
enum {
    $U_RECORD_BYTES = $RECORD_BYTES,
    $U_HEADER_BYTES = $HEADER_BYTES,
    $U_FIELD_COUNT = $FIELD_COUNT,
$FIELD_DECLS};
typedef struct { uint8_t bytes[$U_RECORD_BYTES]; } $P_record_v1;
static const uint8_t $P_schema_prefix[$U_HEADER_BYTES] = {
$HEADER_DATA};

static inline int $P_schema_matches(const $P_record_v1 *record) {
    return record != NULL && memcmp(record->bytes, $P_schema_prefix, $U_HEADER_BYTES) == 0;
}
static inline uint32_t $P_init($P_record_v1 *record) {
    if (record == NULL) return L400_FMT_ARGUMENT;
    memset(record->bytes, 0, $U_RECORD_BYTES);
    memcpy(record->bytes, $P_schema_prefix, $U_HEADER_BYTES);
    return L400_FMT_OK;
}
static inline uint32_t $P_write_slot($P_record_v1 *record, uint32_t offset, uint32_t width, const uint8_t *text, uint32_t length) {
    uint32_t i;
    if (record == NULL || (text == NULL && length != 0)) return L400_FMT_ARGUMENT;
    if (!$P_schema_matches(record)) return L400_FMT_RECORD;
    if (offset < $U_HEADER_BYTES || offset > $U_RECORD_BYTES - 2u || width == 0 || width > $U_RECORD_BYTES - offset - 2u) return L400_FMT_ARGUMENT;
    if (length > width) return L400_FMT_CAPACITY;
    for (i = 0; i < length; ++i) if (text[i] < 32 || text[i] > 126) return L400_FMT_RECORD;
    if (length != 0) memmove(record->bytes + offset + 2u, text, length);
    memset(record->bytes + offset + 2u + length, 0, width - length);
    record->bytes[offset] = (uint8_t)length;
    record->bytes[offset + 1u] = (uint8_t)(length >> 8);
    return L400_FMT_OK;
}
static inline uint32_t $P_read_slot(const $P_record_v1 *record, uint32_t offset, uint32_t width, uint8_t *output, uint32_t capacity, uint32_t *needed) {
    uint32_t length, i;
    if (record == NULL || needed == NULL) return L400_FMT_ARGUMENT;
    if (!$P_schema_matches(record)) return L400_FMT_RECORD;
    if (offset < $U_HEADER_BYTES || offset > $U_RECORD_BYTES - 2u || width == 0 || width > $U_RECORD_BYTES - offset - 2u) return L400_FMT_ARGUMENT;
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
static inline uint32_t $P_validate(const $P_record_v1 *record, const l400_format_request_v1 *request, uint32_t *bad_field) {
    if (record == NULL) return L400_FMT_ARGUMENT;
    if (!$P_schema_matches(record)) {
        if (bad_field != NULL) *bad_field = UINT32_MAX;
        return L400_FMT_RECORD;
    }
    return l400_format_v1_validate(request, record->bytes, $U_RECORD_BYTES, bad_field);
}
$ACCESSORS
#endif
"#;
