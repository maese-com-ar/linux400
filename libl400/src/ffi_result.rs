//! Length-delimited ABI for COBOL and other callers with fixed character fields.
use crate::service::Response;
use std::cell::RefCell;

thread_local! {
    static RESULT: RefCell<Option<Response>> = const { RefCell::new(None) };
}

pub(crate) fn store(response: Response) {
    RESULT.with(|last| *last.borrow_mut() = Some(response));
}

pub(crate) fn store_error(message: String) {
    store(Response {
        version: crate::service::PROTOCOL_VERSION,
        code: "CPF9898".into(),
        message,
        session: None,
        tables: vec![],
    });
}

// ABI statuses: 0 value, 1 SQL NULL, 2 no such result, 3 insufficient capacity,
// 4 invalid buffer. They deliberately do not change the command CPF status.
unsafe fn copy_value(
    value: Option<Option<&str>>,
    buffer: *mut u8,
    capacity: u32,
    length: *mut u32,
) -> u32 {
    if length.is_null() || (capacity != 0 && buffer.is_null()) {
        return 4;
    }
    unsafe { length.write(0) };
    let Some(value) = value else { return 2 };
    let Some(value) = value else { return 1 };
    let Ok(required) = u32::try_from(value.len()) else {
        return 4;
    };
    unsafe { length.write(required) };
    if required > capacity {
        return 3;
    }
    if capacity != 0 {
        // No partial values or partial UTF-8 characters are ever returned.
        unsafe {
            std::ptr::copy_nonoverlapping(value.as_ptr(), buffer, value.len());
            std::ptr::write_bytes(
                buffer.add(value.len()),
                b' ',
                capacity as usize - value.len(),
            );
        }
    }
    0
}

/// Copy a result field as UTF-8, with space padding and no NUL terminator.
/// Table, row and column indices are zero based. NULL and absent values leave
/// the buffer unchanged; insufficient capacity reports the required byte count.
///
/// # Safety
/// `length` must be writable and aligned. `buffer` must point to `capacity`
/// writable bytes (may be null for zero capacity). Output regions must not overlap.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn l400_result_field(
    table: u32,
    row: u32,
    column: u32,
    buffer: *mut u8,
    capacity: u32,
    length: *mut u32,
) -> u32 {
    RESULT.with(|last| {
        let result = last.borrow();
        let value = result
            .as_ref()
            .and_then(|r| r.tables.get(table as usize))
            .and_then(|t| t.rows.get(row as usize))
            .and_then(|r| r.get(column as usize))
            .map(|value| value.as_deref());
        unsafe { copy_value(value, buffer, capacity, length) }
    })
}

/// Copy the last command message with the same buffer rules as result fields.
///
/// # Safety
/// Same pointer requirements as `l400_result_field`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn l400_result_message(
    buffer: *mut u8,
    capacity: u32,
    length: *mut u32,
) -> u32 {
    RESULT.with(|last| {
        let result = last.borrow();
        unsafe {
            copy_value(
                result.as_ref().map(|r| Some(r.message.as_str())),
                buffer,
                capacity,
                length,
            )
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::service::ResultTable;

    #[test]
    fn fields_preserve_exact_text_null_empty_and_buffer_boundaries() {
        store(Response {
            version: 1,
            code: "CPF0000".into(),
            message: "result".into(),
            session: None,
            tables: vec![ResultTable {
                columns: vec![
                    "amount".into(),
                    "null".into(),
                    "empty".into(),
                    "text".into(),
                ],
                rows: vec![vec![
                    Some("99999999999999999999.99".into()),
                    None,
                    Some("".into()),
                    Some("á\t\n".into()),
                ]],
            }],
        });
        let mut buffer = [b'?'; 32];
        let mut length = 99;
        unsafe {
            assert_eq!(
                l400_result_field(0, 0, 0, buffer.as_mut_ptr(), 3, &mut length),
                3
            );
            assert_eq!(length, 23);
            assert_eq!(buffer, [b'?'; 32]);
            assert_eq!(
                l400_result_field(0, 0, 0, buffer.as_mut_ptr(), 32, &mut length),
                0
            );
            assert_eq!(&buffer[..length as usize], b"99999999999999999999.99");
            assert!(buffer[length as usize..].iter().all(|b| *b == b' '));
            let before = buffer;
            assert_eq!(
                l400_result_field(0, 0, 1, buffer.as_mut_ptr(), 32, &mut length),
                1
            );
            assert_eq!(length, 0);
            assert_eq!(buffer, before);
            assert_eq!(
                l400_result_field(0, 0, 2, buffer.as_mut_ptr(), 32, &mut length),
                0
            );
            assert_eq!(length, 0);
            assert_eq!(buffer, [b' '; 32]);
            assert_eq!(
                l400_result_field(0, 0, 3, buffer.as_mut_ptr(), 32, &mut length),
                0
            );
            assert_eq!(&buffer[..length as usize], "á\t\n".as_bytes());
            assert_eq!(
                l400_result_field(0, 0, 3, std::ptr::null_mut(), 0, &mut length),
                3
            );
            assert_eq!(length, 4);
            assert_eq!(
                l400_result_field(0, 1, 0, buffer.as_mut_ptr(), 32, &mut length),
                2
            );
            assert_eq!(
                l400_result_field(0, 0, 0, std::ptr::null_mut(), 32, &mut length),
                4
            );
            assert_eq!(
                l400_result_message(buffer.as_mut_ptr(), 32, std::ptr::null_mut()),
                4
            );
        }
    }

    #[test]
    fn results_are_thread_local_and_error_replaces_stale_rows() {
        store_error("parent".into());
        std::thread::spawn(|| {
            let mut length = 1;
            assert_eq!(
                unsafe { l400_result_message(std::ptr::null_mut(), 0, &mut length) },
                2
            );
            store_error("child".into());
        })
        .join()
        .unwrap();
        let mut buffer = [0; 16];
        let mut length = 0;
        crate::ffi::set_last_cpf("CPF2204");
        unsafe {
            assert_eq!(l400_result_message(buffer.as_mut_ptr(), 16, &mut length), 0);
            assert_eq!(&buffer[..length as usize], b"parent");
            assert_eq!(
                l400_result_field(0, 0, 0, buffer.as_mut_ptr(), 16, &mut length),
                2
            );
        }
        assert_eq!(crate::ffi::l400_last_cpf_code(), 2204);
        crate::ffi::clear_last_cpf();
    }
}
