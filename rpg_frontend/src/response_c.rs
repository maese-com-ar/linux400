use crate::{Diagnostic, Program, RecordAdapter, Span, c_backend, fail, response::ResponseAdapter};
use l400_format_bindings::validate_c_prefix;
use std::fmt::Write;
pub(crate) fn prefix(name: &str) -> Result<(), Diagnostic> {
    validate_c_prefix(name).map_err(|e| fail(Span::START, e.to_string()))?;
    if name.len() > 28 {
        return Err(fail(
            Span::START,
            "RPG response prefix is limited to28bytes for nested SDK namespaces",
        ));
    }
    Ok(())
}
impl Program {
    pub fn c_response_header(
        &self,
        name: &str,
        response: &ResponseAdapter,
        output: &RecordAdapter,
    ) -> Result<String, Diagnostic> {
        prefix(name)?;
        response.check(self)?;
        output.check(&self.symbols)?;
        let ic = response.control.binding().fields().len()
            + response.main.binding().fields().len()
            + response
                .row
                .as_ref()
                .map_or(0, |r| r.binding().fields().len());
        let oc = output.binding().fields().len();
        if ic > 256 || oc > 256 {
            return Err(fail(
                Span::START,
                "Native response call is limited to256inputs/outputs",
            ));
        }
        let error = |e| fail(Span::START, format!("Response SDK: {e}"));
        let upper = name.to_ascii_uppercase();
        let descriptor = format!(
            "{}|{}|{}|{}|{}|{}|{}",
            c_backend::contract(self),
            response.binding.contract(),
            response.control.structure(),
            response.main.structure(),
            response.row.as_ref().map_or("-", |r| r.structure()),
            output.structure(),
            output.binding().signature()
        );
        let key = descriptor.bytes().fold(0xcbf29ce484222325_u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        });
        let mut text = format!(
            "/* DDS-response -> existing L400RPGCALL1, same-target static linkage.\n   Valid caller-owned spans; output may alias wire. written/diagnostic disjoint\n   and aligned. No output/written changes on error; optional diagnostic follows\n   existing invoke semantics. No terminal/job/catalog/history operation. */\n#ifndef L400_RPG_RESPONSE_{upper}_{key:016X}_H\n#define L400_RPG_RESPONSE_{upper}_{key:016X}_H\n#include <stdio.h>\n"
        );
        text.push_str(&self.c_header(name)?);
        text.push_str(
            &response
                .binding
                .c_header(&format!("{name}_dds"))
                .map_err(error)?,
        );
        text.push_str(
            &response
                .control
                .binding()
                .c_header(&format!("{name}_control"))
                .map_err(error)?,
        );
        text.push_str(
            &output
                .binding()
                .c_header(&format!("{name}_out"))
                .map_err(error)?,
        );
        writeln!(text,"#define {upper}_ROW_SELECTED UINT32_MAX\n#define {upper}_ROW_NONE 65535u\nstatic inline uint32_t {name}_response(const uint8_t *wire, uint32_t length, uint32_t selection, uint8_t *output, uint32_t capacity, uint32_t *written, l400_rpg_diagnostic_v1 *diagnostic) {{\n    {name}_dds_info_v1 info;\n    {name}_dds_m_record_v1 main_record;\n    {name}_control_record_v1 control;\n    {name}_out_record_v1 target;\n    l400_rpg_input_v1 inputs[{}] = {{{{0}}}};\n    l400_rpg_output_v1 outputs[{}] = {{{{0}}}};\n    l400_rpg_call_v1 call = {name}_call();\n    uint32_t status, index, has_row=0, count=0;\n    uint8_t id[11] = {{0}};\n    uint8_t number[12];\n    int number_length;\n    if (wire == NULL || output == NULL || written == NULL) return L400_RPG_ARGUMENT;\n    if (capacity < {upper}_OUT_RECORD_BYTES) return L400_RPG_CAPACITY;\n    status={name}_dds_info(wire,length,&info);\n    if (status != L400_FMT_OK) return L400_RPG_INPUT;\n    index = selection == UINT32_MAX ? info.selected : selection;\n    if (index != 65535u) {{\n        if (info.has_data != 1 || index >= info.rows) return L400_RPG_INPUT;\n        has_row=1;\n    }}\n    if (info.has_data && {name}_dds_get_main(wire,length,&main_record) != L400_FMT_OK) return L400_RPG_INPUT;",ic.max(1),oc.max(1)).unwrap();
        if response.row.is_some() {
            writeln!(text,"    {name}_dds_r_record_v1 row_record;\n    if (has_row && {name}_dds_get_row(wire,length,index,id,&row_record) != L400_FMT_OK) return L400_RPG_INPUT;").unwrap();
        } else {
            text.push_str("    if (has_row) return L400_RPG_INPUT;\n");
        }
        writeln!(text, "    (void){name}_control_init(&control);").unwrap();
        for (field, value) in [
            ("KEY", "info.key"),
            ("KIND", "info.kind"),
            ("INDICATOR", "info.indicator"),
            ("HASDATA", "info.has_data"),
            ("ROWCOUNT", "info.rows"),
            ("SELECTED", "info.selected"),
            ("ROWINDEX", "index"),
        ] {
            writeln!(text,"    number_length=snprintf((char *)number,sizeof number,\"%u\",(unsigned){value});\n    if (number_length < 0 || number_length >= (int)sizeof number || {name}_control_set_{field}(&control,number,(uint32_t)number_length) != L400_FMT_OK) return L400_RPG_INPUT;").unwrap();
        }
        writeln!(text,"    if ({name}_control_set_ROWID(&control,id,(uint32_t)strlen((const char *)id)) != L400_FMT_OK) return L400_RPG_INPUT;").unwrap();
        let mut roles = vec![
            (&response.control, format!("{name}_control"), "control", "1"),
            (
                &response.main,
                format!("{name}_dds_m"),
                "main_record",
                "info.has_data",
            ),
        ];
        if let Some(row) = &response.row {
            roles.push((row, format!("{name}_dds_r"), "row_record", "has_row"));
        }
        for (role, (adapter, accessor, record, condition)) in roles.iter().enumerate() {
            for (n, field) in adapter.binding().fields().iter().enumerate() {
                let variable = format!("{}.{}", adapter.structure(), field.name());
                let id = self.symbols.keys().position(|v| v == &variable).unwrap();
                let maximum = c_backend::maximum(self.symbols[&variable].kind);
                writeln!(text,"    uint8_t input_{role}_{n}[{maximum}];\n    uint32_t length_{role}_{n}=0;\n    if ({condition}) {{\n        if ({accessor}_get_{}(&{record},input_{role}_{n},{maximum}u,&length_{role}_{n}) != L400_FMT_OK) return L400_RPG_INPUT;\n        inputs[count++] = (l400_rpg_input_v1){{{id}u,input_{role}_{n},length_{role}_{n}}};\n    }}",field.name()).unwrap();
            }
        }
        for (n, field) in output.binding().fields().iter().enumerate() {
            let full = format!("{}.{}", output.structure(), field.name());
            let id = self.symbols.keys().position(|v| v == &full).unwrap();
            let maximum = c_backend::maximum(self.symbols[&full].kind);
            writeln!(text,"    uint8_t out_{n}[{maximum}];\n    outputs[{n}] = (l400_rpg_output_v1){{{id}u,out_{n},{maximum}u,0}};").unwrap();
        }
        writeln!(text,"    call.inputs=inputs; call.input_count=count;\n    call.outputs=outputs; call.output_count={oc}u; call.diagnostic=diagnostic;\n    status={name}_invoke(&call);\n    if (status != L400_RPG_OK) return status;\n    (void){name}_out_init(&target);").unwrap();
        for (n, field) in output.binding().fields().iter().enumerate() {
            writeln!(text,"    if ({name}_out_set_{}(&target,out_{n},outputs[{n}].length) != L400_FMT_OK) return L400_RPG_PROGRAM;",field.name()).unwrap();
        }
        writeln!(text,"    memmove(output,target.bytes,{upper}_OUT_RECORD_BYTES);\n    *written={upper}_OUT_RECORD_BYTES;\n    return L400_RPG_OK;\n}}\n#endif").unwrap();
        Ok(text)
    }
}
