use super::ResponseBinding;
use crate::{BindingError, Status, error, validate_c_prefix};
use std::fmt::Write;
impl ResponseBinding {
    /// C11 typed main/row readers. Each reader validates the complete response
    /// through the common SDK before changing caller-owned outputs.
    pub fn c_header(&self, prefix: &str) -> Result<String, BindingError> {
        validate_c_prefix(prefix)?;
        if prefix.len() > 32 {
            return Err(error(
                Status::InvalidArgument,
                "Response C prefix is limited to32 characters for generated record namespaces",
            ));
        }
        let upper = prefix.to_ascii_uppercase();
        let main = self.main.c_header(&format!("{prefix}_m"))?;
        let row = self
            .row
            .as_ref()
            .map(|r| r.c_header(&format!("{prefix}_r")))
            .transpose()?
            .unwrap_or_default();
        let bytes = |s: &str| {
            let mut out = String::new();
            for part in s.as_bytes().chunks(24) {
                out.push_str("    ");
                for b in part {
                    write!(out, "{b},").unwrap();
                }
                out.push('\n');
            }
            if out.is_empty() {
                out.push('0');
            }
            out
        };
        let guard_key = format!(
            "{}|{}|{}|{}",
            self.source,
            self.format,
            self.row_format.as_deref().unwrap_or(""),
            self.max_rows
        )
        .bytes()
        .fold(0xcbf29ce484222325_u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        });
        let row_reader = if let Some(row) = &self.row {
            format!(
                r#"
static inline uint32_t {prefix}_get_row(const uint8_t *wire, uint32_t length, uint32_t index,
    uint8_t id[11], {prefix}_r_record_v1 *output) {{
    uint32_t status, offset;
    if (id == NULL || output == NULL) return L400_FMT_ARGUMENT;
    status = {prefix}_check(wire, length);
    if (status != L400_FMT_OK) return status;
    if (wire[11] != 1 || index >= {prefix}_u16(wire + 12)) return L400_FMT_RECORD;
    offset = 28u + {main_bytes}u + index * {stride}u;
    memcpy(id, wire + offset + 1u, 10u); id[10] = 0;
    memcpy(output->bytes, wire + offset + 11u, {row_bytes}u);
    return L400_FMT_OK;
}}
"#,
                main_bytes = self.main.record_len(),
                stride = 11 + row.record_len(),
                row_bytes = row.record_len()
            )
        } else {
            String::new()
        };
        Ok(TEMPLATE
            .replace("$P", prefix)
            .replace("$U", &upper)
            .replace("$KEY", &format!("{guard_key:016X}"))
            .replace("$MAIN_HEADER", &main)
            .replace("$ROW_HEADER", &row)
            .replace("$SOURCE_BYTES", &bytes(&self.source))
            .replace("$FORMAT_BYTES", &bytes(&self.format))
            .replace(
                "$ROW_BYTES",
                &bytes(self.row_format.as_deref().unwrap_or("")),
            )
            .replace("$SL", &self.source.len().to_string())
            .replace("$FL", &self.format.len().to_string())
            .replace(
                "$RL",
                &self.row_format.as_ref().map_or(0, String::len).to_string(),
            )
            .replace("$MR", &self.max_rows.to_string())
            .replace("$MAX", &self.max_bytes.to_string())
            .replace("$MB", &self.main.record_len().to_string())
            .replace("$ROW_READER", &row_reader))
    }
}
const TEMPLATE: &str = r#"/* Generated L4DRSP1 response binding. Callers own valid disjoint spans.
   Every reader performs SDK validation before output. No runtime/terminal I/O. */
#ifndef L400_RESPONSE_$U_$KEY_H
#define L400_RESPONSE_$U_$KEY_H
#ifdef $U_RESPONSE_DEFINED
#error "Response C prefix already used for another binding"
#endif
#define $U_RESPONSE_DEFINED 1
#include "l400_dspf_response_v1.h"
$MAIN_HEADER
$ROW_HEADER
enum { $U_RESPONSE_MAX_BYTES=$MAX, $U_RESPONSE_MAX_ROWS=$MR,
       $U_RESPONSE_HEADER_BYTES=28, $U_NONE_SELECTED=65535 };
typedef struct { uint32_t key, kind, indicator, has_data, rows, selected; } $P_info_v1;
static const uint8_t $P_source[] = { $SOURCE_BYTES };
static const uint8_t $P_format[] = { $FORMAT_BYTES };
static const uint8_t $P_row[] = { $ROW_BYTES };
static inline uint32_t $P_u16(const uint8_t *p) {
    return (uint32_t)p[0] | ((uint32_t)p[1] << 8);
}
static inline uint32_t $P_check(const uint8_t *wire, uint32_t length) {
    static const uint32_t sl=$SL, fl=$FL, rl=$RL, mr=$MR;
    return l400_dspf_response_v1_validate($P_source, &sl, $P_format, &fl,
        $P_row, &rl, &mr, wire, &length);
}
static inline uint32_t $P_info(const uint8_t *wire, uint32_t length, $P_info_v1 *output) {
    uint32_t status;
    $P_info_v1 info;
    if (output == NULL) return L400_FMT_ARGUMENT;
    status = $P_check(wire, length);
    if (status != L400_FMT_OK) return status;
    info.key=wire[8]; info.kind=wire[9]; info.indicator=wire[10]; info.has_data=wire[11];
    info.rows=$P_u16(wire+12); info.selected=$P_u16(wire+14);
    *output=info;
    return L400_FMT_OK;
}
static inline uint32_t $P_get_main(const uint8_t *wire, uint32_t length, $P_m_record_v1 *output) {
    uint32_t status;
    if (output == NULL) return L400_FMT_ARGUMENT;
    status = $P_check(wire, length);
    if (status != L400_FMT_OK) return status;
    if (wire[11] != 1) return L400_FMT_RECORD;
    memcpy(output->bytes, wire+28u, $MB);
    return L400_FMT_OK;
}
$ROW_READER
#endif
"#;
