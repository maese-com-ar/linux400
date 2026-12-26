//! Native test producer only. Runs the actual independent DSPF model in process.
#[path = "../tests/response_native/model.rs"]
mod model;
use l400_format_bindings::Status;
/// # Safety
/// Caller provides a valid disjoint output span and aligned required-length output.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fixture_dspf_response(
    mode: u32,
    output: *mut u8,
    capacity: u32,
    needed: *mut u32,
) -> u32 {
    if needed.is_null() || mode > 4 {
        return Status::InvalidArgument as u32;
    }
    let Some(response) = model::reply(mode) else {
        return Status::InvalidRecord as u32;
    };
    let wire = model::binding().encode(&response).unwrap();
    unsafe {
        needed.write(wire.len() as u32);
    }
    if capacity < wire.len() as u32 {
        return Status::Capacity as u32;
    }
    if output.is_null() {
        return Status::InvalidArgument as u32;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(wire.as_ptr(), output, wire.len());
    }
    0
}
