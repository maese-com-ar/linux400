//! C ABI v1 for caller-owned canonical text arguments to a linked native function.
use super::NativeProgram;
use crate::{Diagnostic, c_backend, runtime};
use std::{
    collections::{BTreeMap, BTreeSet},
    panic::{AssertUnwindSafe, catch_unwind},
    ptr, slice,
};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Input {
    pub variable: u32,
    pub data: *const u8,
    pub length: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Output {
    pub variable: u32,
    pub data: *mut u8,
    pub capacity: u32,
    pub length: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Call {
    pub abi_version: u32,
    pub contract: *const u8,
    pub contract_length: u32,
    pub inputs: *const Input,
    pub input_count: u32,
    pub outputs: *mut Output,
    pub output_count: u32,
    pub diagnostic: *mut CDiagnostic,
}
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct CDiagnostic {
    pub line: u32,
    pub column: u32,
    pub variable: u32,
    pub message_length: u32,
    pub message: [u8; 256],
}
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Argument = 1,
    Contract = 2,
    Input = 3,
    Capacity = 4,
    Program = 5,
    Internal = 6,
}
struct Fault {
    status: Status,
    variable: u32,
    source: Diagnostic,
}
impl Fault {
    fn new(status: Status, variable: u32, message: &str) -> Self {
        Self {
            status,
            variable,
            source: Diagnostic {
                line: 0,
                column: 0,
                message: message.into(),
            },
        }
    }
    fn source(status: Status, variable: u32, source: Diagnostic) -> Self {
        Self {
            status,
            variable,
            source,
        }
    }
}
unsafe fn descriptors<T: Copy>(data: *const T, count: u32) -> Result<Vec<T>, Fault> {
    if count > 256 || (count > 0 && (data.is_null() || !data.is_aligned())) {
        return Err(Fault::new(
            Status::Argument,
            u32::MAX,
            "Invalid bounded descriptor array",
        ));
    }
    if count == 0 {
        return Ok(vec![]);
    }
    // SAFETY: caller owns a readable aligned array; count is bounded above.
    Ok(unsafe { slice::from_raw_parts(data, count as usize) }.to_vec())
}
unsafe fn run(factory: fn() -> Result<NativeProgram, Diagnostic>, call: Call) -> Result<(), Fault> {
    if call.abi_version != 1 || call.contract.is_null() || call.contract_length > 32768 {
        return Err(Fault::new(
            Status::Argument,
            u32::MAX,
            "Invalid ABI version or contract span",
        ));
    }
    let program = factory().map_err(|e| Fault::source(Status::Internal, u32::MAX, e))?;
    // SAFETY: caller provides contract_length readable bytes, bounded above.
    let contract = unsafe { slice::from_raw_parts(call.contract, call.contract_length as usize) };
    if contract != program.c_contract().as_bytes() {
        return Err(Fault::new(
            Status::Contract,
            u32::MAX,
            "RPG variable layout does not match",
        ));
    }
    let inputs = unsafe { descriptors(call.inputs, call.input_count) }?;
    let outputs = unsafe { descriptors(call.outputs, call.output_count) }?;
    let fields = program.layout.symbols.iter().collect::<Vec<_>>();
    let mut values = BTreeMap::new();
    for input in &inputs {
        let (name, symbol) = fields.get(input.variable as usize).ok_or_else(|| {
            Fault::new(Status::Argument, input.variable, "Unknown input variable")
        })?;
        if input.length as usize > c_backend::maximum(symbol.kind)
            || (input.length > 0 && input.data.is_null())
        {
            return Err(Fault::new(
                Status::Argument,
                input.variable,
                "Invalid bounded input span",
            ));
        }
        if values.contains_key(*name) {
            return Err(Fault::new(
                Status::Argument,
                input.variable,
                "Duplicate input variable",
            ));
        }
        let bytes = if input.length == 0 {
            &[][..]
        } else {
            // SAFETY: caller provides readable input.length bytes; we retain no view.
            unsafe { slice::from_raw_parts(input.data, input.length as usize) }
        };
        let text = std::str::from_utf8(bytes)
            .map_err(|_| Fault::new(Status::Input, input.variable, "Input is not UTF-8/ASCII"))?;
        runtime::input(symbol.kind, text, symbol.span)
            .map_err(|e| Fault::source(Status::Input, input.variable, e))?;
        values.insert((*name).clone(), text.to_string());
    }
    let mut seen = BTreeSet::new();
    for out in &outputs {
        if out.variable as usize >= fields.len() || !seen.insert(out.variable) {
            return Err(Fault::new(
                Status::Argument,
                out.variable,
                "Unknown or duplicate output variable",
            ));
        }
    }
    let result = program
        .execute(&values)
        .map_err(|e| Fault::source(Status::Program, u32::MAX, e))?;
    let mut staged = Vec::new();
    let mut ranges = vec![];
    for out in &outputs {
        let name = fields[out.variable as usize].0;
        let value = result
            .text(name)
            .map_err(|e| Fault::source(Status::Internal, out.variable, e))?
            .into_bytes();
        if (out.capacity as usize) < value.len() {
            return Err(Fault::new(
                Status::Capacity,
                out.variable,
                "Output capacity is insufficient",
            ));
        }
        if !value.is_empty() && out.data.is_null() {
            return Err(Fault::new(
                Status::Argument,
                out.variable,
                "NULL output data",
            ));
        }
        let start = out.data as usize;
        let end = start.checked_add(value.len()).ok_or_else(|| {
            Fault::new(
                Status::Argument,
                out.variable,
                "Output address range overflow",
            )
        })?;
        if ranges.iter().any(|&(a, b)| start < b && a < end) {
            return Err(Fault::new(
                Status::Argument,
                out.variable,
                "Output written ranges overlap",
            ));
        }
        ranges.push((start, end));
        staged.push(value);
    }
    // All input data has been copied and every output has been validated.
    for (index, (out, value)) in outputs.iter().zip(staged).enumerate() {
        // SAFETY: caller owns writable output spans and descriptor array. These
        // spans are disjoint; staged buffers are owned Rust allocations.
        unsafe {
            if !value.is_empty() {
                ptr::copy_nonoverlapping(value.as_ptr(), out.data, value.len());
            }
            ptr::addr_of_mut!((*call.outputs.add(index)).length).write(value.len() as u32);
        }
    }
    Ok(())
}
fn diagnostic(fault: Option<&Fault>) -> CDiagnostic {
    let mut out = CDiagnostic {
        line: 0,
        column: 0,
        variable: u32::MAX,
        message_length: 0,
        message: [0; 256],
    };
    if let Some(f) = fault {
        out.line = f.source.line as u32;
        out.column = f.source.column as u32;
        out.variable = f.variable;
        let mut length = f.source.message.len().min(255);
        while !f.source.message.is_char_boundary(length) {
            length -= 1;
        }
        out.message[..length].copy_from_slice(&f.source.message.as_bytes()[..length]);
        out.message_length = length as u32;
    }
    out
}
/// Invoke one statically linked native RPG module. No pointers are retained.
/// # Safety
/// Non-NULL pointers must be valid aligned spans for their declared sizes and
/// lifetime. Call/descriptors/contract/diagnostic are disjoint from all spans.
/// Input data may alias output data; output written ranges must be disjoint.
/// The caller must not concurrently mutate any span. See l400_rpg_v1.h.
pub unsafe fn invoke(factory: fn() -> Result<NativeProgram, Diagnostic>, call: *const Call) -> u32 {
    if call.is_null() || !call.is_aligned() {
        return Status::Argument as u32;
    }
    // SAFETY: caller owns a readable aligned Call for the duration of the call.
    let call = unsafe { call.read() };
    if !call.diagnostic.is_null() && !call.diagnostic.is_aligned() {
        return Status::Argument as u32;
    }
    let outcome = match catch_unwind(AssertUnwindSafe(|| unsafe { run(factory, call) })) {
        Ok(result) => result,
        Err(_) => Err(Fault::new(
            Status::Internal,
            u32::MAX,
            "Internal native module error",
        )),
    };
    if !call.diagnostic.is_null() {
        // SAFETY: optional diagnostic span is writable, aligned and disjoint.
        unsafe {
            call.diagnostic.write(diagnostic(outcome.as_ref().err()));
        }
    }
    outcome.err().map_or(0, |e| e.status as u32)
}
