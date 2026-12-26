use super::{MAX_RESPONSE_BYTES, ResponseBinding};
use crate::{BindingError, Status, error};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    slice,
};

/// Validate a complete caller-owned response; scalar inputs are BY REFERENCE
/// so C and GnuCOBOL use the same ABI without pointer-bearing struct layout.
/// # Safety
/// All pointers except a zero-length row-format must be non-NULL, valid/aligned
/// for their declared sizes and remain readable for this call. No ownership transfer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn l400_dspf_response_v1_validate(
    source: *const u8,
    source_len: *const u32,
    format: *const u8,
    format_len: *const u32,
    row: *const u8,
    row_len: *const u32,
    max_rows: *const u32,
    wire: *const u8,
    wire_len: *const u32,
) -> u32 {
    let result = catch_unwind(AssertUnwindSafe(|| -> Result<(), BindingError> {
        if source.is_null()
            || source_len.is_null()
            || format.is_null()
            || format_len.is_null()
            || row_len.is_null()
            || max_rows.is_null()
            || wire.is_null()
            || wire_len.is_null()
        {
            return Err(error(
                Status::InvalidArgument,
                "NULL required span or scalar",
            ));
        }
        let (sl, fl, rl, mr, wl) = unsafe {
            (
                *source_len as usize,
                *format_len as usize,
                *row_len as usize,
                *max_rows as usize,
                *wire_len as usize,
            )
        };
        if sl > 65536
            || !(1..=10).contains(&fl)
            || rl > 10
            || (rl > 0 && row.is_null())
            || mr > 4096
            || (rl == 0 && mr != 0)
            || wl > MAX_RESPONSE_BYTES
        {
            return Err(error(
                Status::InvalidArgument,
                "Invalid response binding span/capacity",
            ));
        }
        let text = |p, n| {
            std::str::from_utf8(unsafe { slice::from_raw_parts(p, n) })
                .map_err(|_| error(Status::InvalidArgument, "Binding source/names must be text"))
        };
        let source = text(source, sl)?;
        let format = text(format, fl)?;
        let rows = if rl == 0 {
            None
        } else {
            Some((text(row, rl)?, mr))
        };
        let binding = ResponseBinding::compile(source, format, rows)?;
        if wl > binding.max_bytes() {
            return Err(error(
                Status::Capacity,
                "Response length exceeds binding capacity",
            ));
        }
        binding.decode(unsafe { slice::from_raw_parts(wire, wl) })?;
        Ok(())
    }));
    match result {
        Ok(Ok(())) => 0,
        Ok(Err(e)) => e.status as u32,
        Err(_) => Status::Internal as u32,
    }
}
