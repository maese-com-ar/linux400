//! Generated C adapter from SDK records to the existing native RPG text ABI.
//! No new wire encoding, raw Rust entry point, installed CALL or runtime access.
use crate::{Diagnostic, Program, RecordAdapter, Span, c_backend, fail};
use l400_format_bindings::validate_c_prefix;
use std::fmt::Write;

impl Program {
    /// Self-contained C11 header for one input/output SDK record binding.
    /// Link to this program's emit_c_module(prefix) and the same crate version.
    /// The adapter stages all output: bytes and *written stay intact on error.
    pub fn c_record_header(
        &self,
        prefix: &str,
        input: &RecordAdapter,
        output: &RecordAdapter,
    ) -> Result<String, Diagnostic> {
        input.check(&self.symbols)?;
        output.check(&self.symbols)?;
        for name in [
            prefix.to_string(),
            format!("{prefix}_in"),
            format!("{prefix}_out"),
        ] {
            validate_c_prefix(&name).map_err(|e| fail(Span::START, e.to_string()))?;
        }
        let descriptor = format!(
            "{}|{}:{}|{}:{}",
            c_backend::contract(self),
            input.structure(),
            input.binding().signature(),
            output.structure(),
            output.binding().signature()
        );
        let key = descriptor.bytes().fold(0xcbf29ce484222325u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        });
        let upper = prefix.to_ascii_uppercase();
        let mut text = format!(
            "/* Generated SDK-record adapter to L400RPGCALL1.\n   Caller owns valid byte spans. Input/output may alias. written and optional\n   diagnostic must be aligned and disjoint from all record spans and each other.\n   On nonzero return, output bytes and *written remain unchanged.\n   Adapter preflight does not write diagnostic; native invoke retains its v1\n   diagnostic semantics. Other RPG variables start at their declared defaults.\n   Static same-target linkage only; no job/catalog identity or SQL/record I/O. */\n#ifndef L400_RPG_RECORD_{upper}_{key:016X}_H\n#define L400_RPG_RECORD_{upper}_{key:016X}_H\n"
        );
        text.push_str(&self.c_header(prefix)?);
        for (suffix, binding) in [("in", input.binding()), ("out", output.binding())] {
            text.push_str(
                &binding
                    .c_header(&format!("{prefix}_{suffix}"))
                    .map_err(|e| fail(Span::START, e.to_string()))?,
            );
        }
        let ic = input.binding().fields().len();
        let oc = output.binding().fields().len();
        writeln!(text,"static inline uint32_t {prefix}_records(const uint8_t *input, uint32_t input_length, uint8_t *output, uint32_t output_capacity, uint32_t *written, l400_rpg_diagnostic_v1 *diagnostic) {{\n    {prefix}_in_record_v1 source;\n    {prefix}_out_record_v1 target;\n    l400_rpg_input_v1 inputs[{}] = {{{{0}}}};\n    l400_rpg_output_v1 outputs[{}] = {{{{0}}}};\n    l400_rpg_call_v1 call = {prefix}_call();\n    uint32_t status;\n    if (input == NULL || output == NULL || written == NULL || input_length != {upper}_IN_RECORD_BYTES) return L400_RPG_ARGUMENT;\n    if (output_capacity < {upper}_OUT_RECORD_BYTES) return L400_RPG_CAPACITY;\n    memcpy(source.bytes, input, {upper}_IN_RECORD_BYTES);\n    if (!{prefix}_in_schema_matches(&source)) return L400_RPG_INPUT;",ic.max(1),oc.max(1)).unwrap();
        for (direction, adapter) in [("in", input), ("out", output)] {
            for (n, field) in adapter.binding().fields().iter().enumerate() {
                let full = format!("{}.{}", adapter.structure(), field.name());
                let id = self
                    .symbols
                    .keys()
                    .position(|name| name == &full)
                    .expect("validated record field");
                let capacity = c_backend::maximum(self.symbols[&full].kind);
                writeln!(text, "    uint8_t {direction}{n}[{capacity}];").unwrap();
                if direction == "in" {
                    writeln!(text,"    uint32_t length{n} = 0;\n    if ({prefix}_in_get_{}(&source, in{n}, {capacity}u, &length{n}) != L400_FMT_OK) return L400_RPG_INPUT;\n    inputs[{n}] = (l400_rpg_input_v1){{{id}u, in{n}, length{n}}};",field.name()).unwrap();
                } else {
                    writeln!(
                        text,
                        "    outputs[{n}] = (l400_rpg_output_v1){{{id}u, out{n}, {capacity}u, 0}};"
                    )
                    .unwrap();
                }
            }
        }
        writeln!(text,"    call.inputs = inputs; call.input_count = {ic}u;\n    call.outputs = outputs; call.output_count = {oc}u;\n    call.diagnostic = diagnostic;\n    status = {prefix}_invoke(&call);\n    if (status != L400_RPG_OK) return status;\n    (void){prefix}_out_init(&target);").unwrap();
        for (n, field) in output.binding().fields().iter().enumerate() {
            writeln!(text,"    if ({prefix}_out_set_{}(&target, out{n}, outputs[{n}].length) != L400_FMT_OK) return L400_RPG_PROGRAM;",field.name()).unwrap();
        }
        writeln!(text,"    memmove(output, target.bytes, {upper}_OUT_RECORD_BYTES);\n    *written = {upper}_OUT_RECORD_BYTES;\n    return L400_RPG_OK;\n}}\n#endif").unwrap();
        Ok(text)
    }
}
