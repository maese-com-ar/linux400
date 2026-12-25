//! Explicit native text module entry; no outer CALL completion at this boundary.
#[cfg(any(not(feature = "llvm-backend"), test))]
pub(crate) const HEADER: &str = include_str!("../../../../libl400/include/l400_runtime.h");
pub(crate) use l400::compiler::{CL_MODULE_ABI as ABI, cl_module_entry as entry_name};

#[cfg(any(not(feature = "llvm-backend"), test))]
pub(super) fn prologue(entry: &str, parameters: usize) -> String {
    format!(
        r#"l400_clear_status();
    if (count > L400_CL_MODULE_MAX_PARAMETERS || count > {parameters}u || (count && !arguments)) {{
        l400_set_status_cpf("CPF0006"); return l400_last_cpf_code();
    }}
    size_t total = 0;
    for (uint32_t i = 0; i < count; i++) {{
        if (!arguments[i]) {{l400_set_status_cpf("CPF0006"); return l400_last_cpf_code();}}
        size_t length = strnlen(arguments[i], L400_CL_MODULE_MAX_ARGUMENT_BYTES + 1u);
        if (length > L400_CL_MODULE_MAX_ARGUMENT_BYTES || !l400_cl_utf8(arguments[i], length)
            || length + 1u > L400_CL_MODULE_MAX_TOTAL_BYTES - total) {{
            l400_set_status_cpf("CPF0006"); return l400_last_cpf_code();
        }}
        total += length + 1u;
    }}
    int argc = (int)count + 1;
    const char *argv[L400_CL_MODULE_MAX_PARAMETERS + 1u];
    argv[0] = "{entry}";
    for (uint32_t i = 0; i < count; i++) argv[i + 1u] = arguments[i];"#
    )
}
