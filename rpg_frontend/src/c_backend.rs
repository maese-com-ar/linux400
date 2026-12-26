use crate::{Diagnostic, Program, Span, Type, fail};
use l400_format_bindings::validate_c_prefix;
use std::fmt::Write;

pub(crate) fn maximum(kind: Type) -> usize {
    match kind {
        Type::Character(n) => n,
        Type::Indicator => 4,
        Type::Integer16 => 6,
        Type::Packed(d) => {
            d.precision() as usize
                + 1
                + usize::from(d.scale() > 0)
                + usize::from(d.scale() == d.precision())
        }
    }
}
pub(crate) fn contract(program: &Program) -> String {
    let mut out = String::from("L400RPGCALL1");
    for (id, (name, s)) in program.symbols.iter().enumerate() {
        let kind = match s.kind {
            Type::Character(n) => format!("C{n}"),
            Type::Packed(d) => format!("D{},{}", d.precision(), d.scale()),
            Type::Indicator => "I".into(),
            Type::Integer16 => "S16".into(),
        };
        write!(out, "|{id}:{name}:{kind}").unwrap();
    }
    out
}
fn prefix(name: &str) -> Result<(), Diagnostic> {
    validate_c_prefix(name).map_err(|e| fail(Span::START, e.to_string()))
}
pub(crate) fn module(program: &Program, name: &str) -> Result<String, Diagnostic> {
    module_profile(program, name, false)
}
pub(crate) fn module_profile(
    program: &Program,
    name: &str,
    inspection: bool,
) -> Result<String, Diagnostic> {
    prefix(name)?;
    let mut out = if inspection {
        crate::rust_backend::emit_inspection(program)?
    } else {
        program.emit_rust_module()?
    };
    writeln!(out,"\n/// # Safety\n/// Follow the caller-owned span/alias contract in l400_rpg_v1.h.\n#[unsafe(no_mangle)]\npub unsafe extern \"C\" fn {name}_invoke(call: *const native::c::Call) -> u32 {{\n    unsafe {{ native::c::invoke(program, call) }}\n}}").unwrap();
    Ok(out)
}
pub(crate) fn header(program: &Program, name: &str) -> Result<String, Diagnostic> {
    prefix(name)?;
    let upper = name.to_ascii_uppercase();
    let signature = contract(program);
    let key = signature.bytes().fold(0xcbf29ce484222325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
    });
    let mut out = format!(
        "/* Generated L400RPGCALL1 layout, not a program identity or authority. */\n#ifndef L400_RPG_{upper}_{key:016X}_H\n#define L400_RPG_{upper}_{key:016X}_H\n#ifdef {upper}_RPG_BINDING_DEFINED\n#error \"Prefix already used for a different RPG variable layout\"\n#endif\n#define {upper}_RPG_BINDING_DEFINED 1\n#include <string.h>\n#include \"l400_rpg_v1.h\"\nenum {{ {upper}_VARIABLE_COUNT = {} }};\nstatic const uint8_t {name}_contract[] = \"{signature}\";\nstatic const l400_rpg_variable_v1 {name}_variables[] = {{\n",
        program.symbols.len()
    );
    if program.symbols.is_empty() {
        out.push_str("    {\"\", 0, 0, 0, 0},\n");
    }
    for (variable, s) in &program.symbols {
        let (tag, p, scale) = match s.kind {
            Type::Character(_) => (1, 0, 0),
            Type::Packed(d) => (2, d.precision(), d.scale()),
            Type::Indicator => (3, 0, 0),
            Type::Integer16 => (4, 0, 0),
        };
        writeln!(
            out,
            "    {{\"{variable}\", {tag}, {}, {p}, {scale}}},",
            maximum(s.kind)
        )
        .unwrap();
    }
    writeln!(out,"}};\nstatic inline uint32_t {name}_variable_id(const char *name, uint32_t length) {{\n    uint32_t i, count = {upper}_VARIABLE_COUNT;\n    if (name == NULL || length == 0 || length > 65) return UINT32_MAX;\n    for (i = 0; i < count; ++i) {{\n        if (strlen({name}_variables[i].name) == length && memcmp(name, {name}_variables[i].name, length) == 0) return i;\n    }}\n    return UINT32_MAX;\n}}\nstatic inline l400_rpg_call_v1 {name}_call(void) {{\n    l400_rpg_call_v1 call;\n    memset(&call, 0, sizeof(call));\n    call.abi_version = 1;\n    call.contract = {name}_contract;\n    call.contract_length = (uint32_t)sizeof({name}_contract) - 1u;\n    return call;\n}}\n#ifdef __cplusplus\nextern \"C\" {{\n#endif\nuint32_t {name}_invoke(const l400_rpg_call_v1 *call);\n#ifdef __cplusplus\n}}\n#endif\n#endif").unwrap();
    Ok(out)
}
