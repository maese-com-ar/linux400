//! Explicit text argv/result projection; no installed job, environment or runtime calls.
use super::NativeProgram;
use crate::{Diagnostic, Execution, Program, Span, Symbol, fail, normalize, runtime};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
};

pub const MAX_ARGUMENTS: usize = 64;
pub const MAX_ARGUMENT_BYTES: usize = 4096;
pub const MAX_TOTAL_BYTES: usize = 65536;

#[derive(Debug, Clone)]
pub struct Bindings {
    parameters: Vec<(String, Symbol)>,
    results: Vec<(String, Symbol)>,
}
impl Bindings {
    /// Bind named globals and qualified fields explicitly. Missing arguments
    /// retain the program's `INZ` values. Bindings carry no object identity.
    pub fn for_program(
        program: &Program,
        parameters: &[&str],
        results: &[&str],
    ) -> Result<Self, Diagnostic> {
        let resolve = |names: &[&str]| -> Result<Vec<(String, Symbol)>, Diagnostic> {
            if names.len() > MAX_ARGUMENTS {
                return Err(fail(
                    Span::START,
                    "At most64 explicit entry bindings per direction",
                ));
            }
            let mut seen = BTreeSet::new();
            names
                .iter()
                .map(|name| {
                    let name = normalize(name)
                        .ok_or_else(|| fail(Span::START, "Invalid entry binding name"))?;
                    if !seen.insert(name.clone()) {
                        return Err(fail(Span::START, "Duplicate entry binding"));
                    }
                    let symbol = program.symbols.get(&name).ok_or_else(|| {
                        fail(Span::START, format!("Unknown global entry binding {name}"))
                    })?;
                    Ok((name, symbol.clone()))
                })
                .collect()
        };
        Ok(Self {
            parameters: resolve(parameters)?,
            results: resolve(results)?,
        })
    }
    pub fn for_native(
        program: &NativeProgram,
        parameters: &[&str],
        results: &[&str],
    ) -> Result<Self, Diagnostic> {
        Self::for_program(&program.layout, parameters, results)
    }
    pub fn parameter_names(&self) -> impl Iterator<Item = &str> {
        self.parameters.iter().map(|(n, _)| n.as_str())
    }
    pub fn result_names(&self) -> impl Iterator<Item = &str> {
        self.results.iter().map(|(n, _)| n.as_str())
    }

    /// Validate every supplied value before the caller executes its body.
    /// No charset conversion, silent truncation, positional inference or copy-out.
    pub fn arguments(
        &self,
        arguments: impl IntoIterator<Item = OsString>,
    ) -> Result<BTreeMap<String, String>, Diagnostic> {
        let mut values = BTreeMap::new();
        let mut total = 0usize;
        for (index, argument) in arguments.into_iter().enumerate() {
            let (name, symbol) = self
                .parameters
                .get(index)
                .ok_or_else(|| fail(Span::START, "Too many positional entry arguments"))?;
            let value = argument
                .into_string()
                .map_err(|_| fail(symbol.span, "Entry argument is not UTF-8/ASCII"))?;
            total = total
                .checked_add(value.len())
                .filter(|n| *n <= MAX_TOTAL_BYTES)
                .ok_or_else(|| fail(symbol.span, "Entry arguments exceed65536 bytes"))?;
            if value.len() > MAX_ARGUMENT_BYTES {
                return Err(fail(symbol.span, "Entry argument exceeds4096 bytes"));
            }
            runtime::input(symbol.kind, &value, symbol.span)?;
            values.insert(name.clone(), value);
        }
        Ok(values)
    }

    /// Prepare all declared NAME=value messages before any external output.
    pub fn messages(&self, execution: &Execution) -> Result<Vec<String>, Diagnostic> {
        let mut total = 0usize;
        self.results
            .iter()
            .map(|(name, expected)| {
                if !execution
                    .symbols
                    .get(name)
                    .is_some_and(|s| s.kind == expected.kind)
                {
                    return Err(fail(
                        expected.span,
                        "Entry result layout differs from bound program",
                    ));
                }
                let message = format!("{name}={}", execution.text(name)?);
                total = total
                    .checked_add(message.len())
                    .filter(|n| *n <= MAX_TOTAL_BYTES)
                    .ok_or_else(|| {
                        fail(expected.span, "Entry result messages exceed65536 bytes")
                    })?;
                if message.contains('\0') {
                    return Err(fail(expected.span, "Entry result contains NUL"));
                }
                Ok(message)
            })
            .collect()
    }
}

pub(crate) fn emit(
    program: &Program,
    prefix: &str,
    parameters: &[&str],
    results: &[&str],
) -> Result<String, Diagnostic> {
    emit_mode(program, prefix, parameters, results, false, false)
}
pub(crate) fn emit_linked(
    program: &Program,
    prefix: &str,
    parameters: &[&str],
    results: &[&str],
) -> Result<String, Diagnostic> {
    emit_mode(program, prefix, parameters, results, true, false)
}
/// Produce a linked native entry with optional read-only statement stops.
/// Only the service supplies an inherited channel to a reviewed CALL.
pub fn emit_instrumented(
    program: &Program,
    prefix: &str,
    parameters: &[&str],
    results: &[&str],
) -> Result<String, Diagnostic> {
    emit_mode(program, prefix, parameters, results, true, true)
}
fn emit_mode(
    program: &Program,
    prefix: &str,
    parameters: &[&str],
    results: &[&str],
    linked: bool,
    inspection: bool,
) -> Result<String, Diagnostic> {
    let mut module = crate::c_backend::module_profile(program, prefix, inspection)?;
    let bindings = Bindings::for_program(program, parameters, results)?;
    use std::fmt::Write;
    writeln!(module, "\n// Explicit Linux/400 text entry profile; unlinked, not installed.\nconst ENTRY_PARAMETERS: &[&str] = &{:?};\nconst ENTRY_RESULTS: &[&str] = &{:?};", bindings.parameter_names().collect::<Vec<_>>(), bindings.result_names().collect::<Vec<_>>()).unwrap();
    if linked {
        module.push_str("\nextern crate l400 as __l400_runtime;\nuse __l400_runtime::ffi::{l400_clear_status, l400_set_status_cpf, l400_sndpgmmsg, l400_finish_program};\n");
    } else {
        module.push_str(
            r#"
unsafe extern "C" {
    fn l400_clear_status();
    fn l400_set_status_cpf(code: *const std::ffi::c_char);
    fn l400_sndpgmmsg(message: *const std::ffi::c_char);
    fn l400_finish_program() -> u32;
}
"#,
        );
    }
    module.push_str(r#"
fn entry_messages() -> Result<Vec<std::ffi::CString>, Diagnostic> {
    let compiled = program()?;
    let bindings = native::entry::Bindings::for_native(&compiled, ENTRY_PARAMETERS, ENTRY_RESULTS)?;
    let inputs = bindings.arguments(std::env::args_os().skip(1))?;
    let execution = compiled.execute(&inputs)?;
    bindings.messages(&execution)?.into_iter().map(|text| {
        std::ffi::CString::new(text).map_err(|_| Diagnostic { line: 1, column: 1, message: "Entry message contains NUL".into() })
    }).collect()
}
"#);
    let clear = if linked {
        "l400_clear_status()"
    } else {
        "unsafe { l400_clear_status() }"
    };
    let finish = if linked {
        "l400_finish_program()"
    } else {
        "unsafe { l400_finish_program() }"
    };
    writeln!(module, "fn main() -> std::process::ExitCode {{\n    // Existing FFI owns status/context/return; no broker, socket or job fallback.\n    {clear};").unwrap();
    module.push_str(r#"
    match entry_messages() {
        Ok(messages) => for message in messages {
            unsafe { l400_sndpgmmsg(message.as_ptr()) };
        },
        Err(error) => {
            let message = error.to_string().chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>();
            if let Ok(message) = std::ffi::CString::new(message) {
                unsafe { l400_sndpgmmsg(message.as_ptr()) };
            }
            unsafe { l400_set_status_cpf(c"CPF0006".as_ptr()) };
        }
    }
"#);
    writeln!(
        module,
        "    std::process::ExitCode::from({finish} as u8)\n}}"
    )
    .unwrap();
    Ok(module)
}
