use crate::{BindingError, DataType, Kind, RecordBinding, Status, error};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    ptr, slice,
};

#[repr(C)]
pub struct CRequest {
    pub source: *const u8,
    pub source_len: u32,
    pub kind: u32,
    pub format: *const u8,
    pub format_len: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct CField {
    pub name: [u8; 11],
    pub data_type: u32,
    pub offset: u32,
    pub width: u32,
    pub precision: u32,
    pub scale: u32,
    pub usage: u32,
}

unsafe fn binding(request: *const CRequest) -> Result<RecordBinding, BindingError> {
    if request.is_null() {
        return Err(error(Status::InvalidArgument, "NULL request"));
    }
    // SAFETY: the C caller owns a valid aligned request for the call duration.
    let request = unsafe { &*request };
    if request.source.is_null()
        || request.source_len > 65536
        || request.format.is_null()
        || !(1..=10).contains(&request.format_len)
    {
        return Err(error(
            Status::InvalidArgument,
            "Invalid bounded source/name span",
        ));
    }
    let kind = match request.kind {
        1 => Kind::Display,
        2 => Kind::Printer,
        _ => return Err(error(Status::InvalidArgument, "Unknown binding kind")),
    };
    // SAFETY: lengths are bounded; readable, non-overlapping spans are the caller's contract.
    let source = unsafe { slice::from_raw_parts(request.source, request.source_len as usize) };
    let format = unsafe { slice::from_raw_parts(request.format, request.format_len as usize) };
    let source = std::str::from_utf8(source)
        .map_err(|_| error(Status::InvalidSource, "Source is not text"))?;
    let format = std::str::from_utf8(format)
        .map_err(|_| error(Status::InvalidArgument, "Format is not text"))?;
    RecordBinding::compile(kind, source, format)
}
fn guarded(call: impl FnOnce() -> Result<(), BindingError>) -> u32 {
    match catch_unwind(AssertUnwindSafe(call)) {
        Ok(Ok(())) => 0,
        Ok(Err(e)) => e.status as u32,
        Err(_) => Status::Internal as u32,
    }
}

/// # Safety
/// All non-NULL pointers must refer to valid aligned, disjoint spans of the
/// declared size, alive for the call. Output metadata pointers are required.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn l400_format_v1_describe(
    request: *const CRequest,
    fields: *mut CField,
    capacity: u32,
    count: *mut u32,
    bytes: *mut u32,
) -> u32 {
    guarded(|| {
        if count.is_null() || bytes.is_null() {
            return Err(error(
                Status::InvalidArgument,
                "Output metadata is required",
            ));
        }
        let binding = unsafe { binding(request) }?;
        unsafe {
            count.write(binding.fields().len() as u32);
            bytes.write(binding.record_len() as u32);
        }
        if capacity < (binding.fields().len() as u32) {
            return Err(error(
                Status::Capacity,
                "Descriptor capacity is insufficient",
            ));
        }
        if !binding.fields().is_empty() && fields.is_null() {
            return Err(error(Status::InvalidArgument, "NULL descriptor output"));
        }
        for (index, field) in binding.fields().iter().enumerate() {
            let mut name = [0; 11];
            name[..field.name().len()].copy_from_slice(field.name().as_bytes());
            let (data_type, precision, scale) = match field.kind() {
                DataType::Character { .. } => (1, 0, 0),
                DataType::Decimal { precision, scale } => (2, *precision, *scale),
                _ => unreachable!(),
            };
            let descriptor = CField {
                name,
                data_type,
                offset: field.offset() as u32,
                width: field.width() as u32,
                precision,
                scale,
                usage: field.usage(),
            };
            unsafe {
                ptr::write(fields.add(index), descriptor);
            }
        }
        Ok(())
    })
}

/// # Safety
/// Request and output spans follow the describe contract. `needed` is required.
/// The buffer is untouched on invalid input or insufficient capacity.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn l400_format_v1_init(
    request: *const CRequest,
    output: *mut u8,
    capacity: u32,
    needed: *mut u32,
) -> u32 {
    guarded(|| {
        if needed.is_null() {
            return Err(error(
                Status::InvalidArgument,
                "Required-length output is NULL",
            ));
        }
        let binding = unsafe { binding(request) }?;
        unsafe {
            needed.write(binding.record_len() as u32);
        }
        if capacity < binding.record_len() as u32 {
            return Err(error(Status::Capacity, "Record capacity is insufficient"));
        }
        if output.is_null() {
            return Err(error(Status::InvalidArgument, "NULL record output"));
        }
        let initialized = binding.initialize();
        unsafe {
            ptr::copy_nonoverlapping(initialized.as_ptr(), output, initialized.len());
        }
        Ok(())
    })
}

/// # Safety
/// The record must be readable for `length` bytes. Optional `bad_field`, when
/// non-NULL, must be aligned and writable. Inputs/outputs must not overlap.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn l400_format_v1_validate(
    request: *const CRequest,
    input: *const u8,
    length: u32,
    bad_field: *mut u32,
) -> u32 {
    guarded(|| {
        if input.is_null() || length > 65535 {
            return Err(error(Status::InvalidArgument, "Invalid record span"));
        }
        let binding = unsafe { binding(request) }?;
        if !bad_field.is_null() {
            unsafe {
                bad_field.write(u32::MAX);
            }
        }
        let input = unsafe { slice::from_raw_parts(input, length as usize) };
        if let Err(error) = binding.decode(input) {
            if !bad_field.is_null() {
                unsafe {
                    bad_field.write(error.field.map_or(u32::MAX, |i| i as u32));
                }
            }
            return Err(error);
        }
        Ok(())
    })
}
